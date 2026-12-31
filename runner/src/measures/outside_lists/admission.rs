//! Exact new lock entries, including indirect ones. The archive is never opened.
#[cfg(test)]
mod tests;
use super::{Answers, ChangeStatus, MeasureId, NAME, Place, Reason, SideSet, View, packages};
use crate::adapters::Admission;
use crate::engine::answer::{BaseMatch, Finding, LineRange};
use crate::formats::{FormatFile, Formats, archive_digests};
use crate::measures::dependencies::registry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("new-dependency-admission");

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Entry<'a> {
    path: &'a Arc<Path>,
    key: String,
    source: &'a str,
}
struct Site {
    line: u32,
    digest: Option<usize>,
}
type Entries<'a> = BTreeMap<Entry<'a>, Vec<Site>>;

fn entries(data: &Formats) -> Result<Entries<'_>, Reason> {
    let mut out = Entries::new();
    for file in &data.locks {
        let kind = match file.path.file_name().and_then(|n| n.to_str()) {
            Some("Cargo.lock") => "cargo",
            Some("package-lock.json" | "pnpm-lock.yaml") => "npm",
            Some("uv.lock") => "pypi",
            Some("go.sum") => continue,
            _ => return Err(Reason::UnknownForm),
        };
        let external = file
            .packages
            .iter()
            .filter_map(|p| p.source.as_deref().map(|s| (p, s)));
        for (index, (p, source)) in external.enumerate() {
            let (_, key) = packages::identity(kind, &p.name, &p.version)?;
            let item = Entry {
                path: &file.path,
                key,
                source,
            };
            out.entry(item).or_default().push(Site {
                line: p.line,
                digest: Some(index),
            });
        }
    }
    for module in &data.manifests {
        if !module.path.ends_with("go.mod") {
            continue;
        }
        for dep in module.dependencies.iter().chain(&module.indirect) {
            let (_, key) = packages::identity("golang", &dep.name, &dep.wanted)?;
            let item = Entry {
                path: &module.path,
                key,
                source: "registry",
            };
            out.entry(item).or_default().push(Site {
                line: dep.line,
                digest: None,
            });
        }
    }
    Ok(out)
}

fn selected<'a>(head: &'a Formats, bases: &'a [Formats]) -> Result<Entries<'a>, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut result = entries(head)?;
    let mut seen = BTreeMap::new();
    let mut other_paths = BTreeSet::new();
    for (i, base) in bases.iter().enumerate() {
        for key in entries(base)?.into_keys() {
            if i > 0 {
                other_paths.insert((key.key.clone(), key.source));
            }
            *seen.entry(key).or_insert(0_usize) += 1;
        }
    }
    result.retain(|entry, _| seen.get(entry).copied().unwrap_or_default() != bases.len());
    for entry in result.keys() {
        if seen.contains_key(entry) || other_paths.contains(&(entry.key.clone(), entry.source)) {
            return Err(Reason::UnclearLink);
        }
    }
    Ok(result)
}
fn keys(items: &Entries<'_>) -> Vec<String> {
    items
        .keys()
        .map(|e| e.key.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
pub(crate) fn admission_items(head: &Formats, bases: &[Formats]) -> Vec<String> {
    selected(head, bases).map_or_else(|_err| Vec::new(), |items| keys(&items))
}

#[derive(Default)]
struct Digests {
    rows: BTreeMap<Arc<Path>, Vec<bool>>,
    modules: BTreeMap<(Arc<Path>, String), bool>,
}

fn relevant(path: &Path) -> bool {
    packages::relevant(path) || path.ends_with("go.sum")
}

fn inspect(
    view: &View<'_>,
    out: &mut Answers<'_>,
    data: &Formats,
    side: SideSet,
) -> Result<Digests, Reason> {
    if let Some(gap) = data.gaps.iter().find(|g| relevant(&g.path)) {
        return Err(gap.reason);
    }
    let mut digests = Digests::default();
    let mut locks: BTreeMap<_, _> = data.locks.iter().map(|l| (&l.path, l)).collect();
    let mut modules: BTreeSet<_> = data
        .manifests
        .iter()
        .map(|m| &m.path)
        .filter(|p| p.ends_with("go.mod"))
        .collect();
    for (id, file) in view.sources().numbered() {
        if !file.side.has(side) || !relevant(&file.path) {
            continue;
        }
        let path = &file.path;
        let text = view.read_text(file)?;
        if !(path.ends_with("go.sum")
            || (side != SideSet::HEAD && crate::formats::empty_prior_lock(path, &text)?))
        {
            packages::validate(view, path, &text)?;
        }
        if path.ends_with("go.mod") {
            if !modules.remove(path) {
                return Err(Reason::PartUnread);
            }
        } else {
            let lock = locks.remove(path).ok_or(Reason::PartUnread)?;
            view.work().draw(lock.packages.len() as u64)?;
            let flags = archive_digests(&FormatFile { path, text: &text }, view.work())?;
            let external = lock.packages.iter().filter(|p| p.source.is_some());
            if flags.len() != external.clone().count() {
                return Err(Reason::PartUnread);
            }
            if side == SideSet::HEAD {
                digests.add(path, external, flags)?;
            }
        }
        out.inspected(ROW, side, id);
    }
    if !locks.is_empty() || !modules.is_empty() {
        return Err(Reason::PartUnread);
    }
    Ok(digests)
}

impl Digests {
    fn add<'a>(
        &mut self,
        path: &Arc<Path>,
        external: impl Iterator<Item = &'a crate::formats::LockedPackage>,
        flags: Vec<bool>,
    ) -> Result<(), Reason> {
        if path.ends_with("go.sum") {
            let module: Arc<Path> = Arc::from(path.with_file_name("go.mod"));
            for (p, flag) in external.zip(flags) {
                let (_, key) = packages::identity("golang", &p.name, &p.version)?;
                if self
                    .modules
                    .insert((Arc::clone(&module), key), flag)
                    .is_some()
                {
                    return Err(Reason::UnclearLink);
                }
            }
        } else {
            self.rows.insert(Arc::clone(path), flags);
        }
        Ok(())
    }

    fn present(&self, entry: &Entry<'_>, site: &Site) -> Result<bool, Reason> {
        match site.digest {
            Some(index) => self
                .rows
                .get(entry.path)
                .and_then(|v| v.get(index))
                .copied()
                .ok_or(Reason::PartUnread),
            None => Ok(self
                .modules
                .get(&(Arc::clone(entry.path), entry.key.clone()))
                .copied()
                .unwrap_or(false)),
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let evidence = view.evidence(NAME.0)?;
    if !evidence.done.contains_key(ROW.0) && evidence.left_out_of(ROW.0).next().is_none() {
        return Err(Reason::ToolAbsent);
    }
    out.looked(ROW, 0);
    let head = view.formats()?;
    let bases = view.base_formats()?;
    let digests = inspect(view, out, head, SideSet::HEAD)?;
    for (i, base) in bases.iter().enumerate() {
        inspect(view, out, base, SideSet::base(i))?;
    }
    let items = selected(head, bases)?;
    if items.is_empty() {
        return Ok(());
    }
    let changed = view.change()?;
    let moved: BTreeSet<_> = changed
        .files
        .iter()
        .filter(|f| f.status == ChangeStatus::Renamed)
        .map(|f| &f.path)
        .collect();

    let stamp = crate::clock::utc_time(crate::clock::now());
    let mut date = None;
    let readings = crate::measures::package_records::read(
        evidence,
        ROW,
        &keys(&items),
        Reason::ItemLeftOut,
        |key, fact| {
            let record = Admission::read(key, fact)?;
            if !evidence.tree.is_empty() && record.date != stamp[..10] {
                return Err(Reason::ListTooOld);
            }
            if date
                .replace(record.date.clone())
                .is_some_and(|earlier| earlier != record.date)
            {
                return Err(Reason::UnknownForm);
            }
            Ok(record)
        },
    )?;

    let mut checks = BTreeMap::<(&Arc<Path>, &str), Check>::new();
    for (entry, sites) in &items {
        view.work().draw(sites.len() as u64)?;
        let key = entry.key.as_str();
        if moved.contains(entry.path) {
            out.unresolved_item(
                ROW,
                crate::measures::tool_reports::gap(key, Reason::UnclearLink),
            );
            continue;
        }
        let reading = readings
            .get(key)
            .ok_or(Reason::ItemLeftOut)?
            .as_ref()
            .map_err(|why| *why);
        let result = checks.entry((entry.path, key)).or_default();
        result.include(entry, sites, &digests, reading)?;
    }
    for ((path, key), check) in checks {
        check.emit(out, path, key, bases.len());
    }
    out.weighed(ROW);
    Ok(())
}

/// Group installations by lock and version, even when two JSON entries share a line.
#[derive(Default)]
struct Check {
    first: Option<u32>,
    local: Option<u32>,
    foreign: bool,
    missing: bool,
    publication: Option<(String, bool)>,
    gap: Option<Reason>,
}
impl Check {
    fn include(
        &mut self,
        entry: &Entry<'_>,
        sites: &[Site],
        digests: &Digests,
        reading: Result<&Admission, Reason>,
    ) -> Result<(), Reason> {
        let (kind, _) = entry.key.split_once('/').ok_or(Reason::UnknownForm)?;
        let implicit = entry.source == "registry" && matches!(kind, "golang" | "npm");
        let foreign = !implicit && !registry(kind, entry.source);
        self.foreign |= foreign;
        for site in sites {
            let missing = !digests.present(entry, site)?;
            self.missing |= missing;
            if foreign || missing {
                self.local.get_or_insert(site.line);
            }
        }
        match reading.and_then(|r| r.check(kind, entry.source)) {
            Ok((note, waived)) => {
                self.first = sites.first().map(|s| s.line);
                self.publication = note.map(|s| (s, waived));
            }
            Err(reason) => self.gap = Some(reason),
        }
        Ok(())
    }

    fn emit(self, out: &mut Answers<'_>, path: &Arc<Path>, key: &str, bases: usize) {
        if let Some(reason) = self.gap {
            out.unresolved_item(ROW, crate::measures::tool_reports::gap(key, reason));
            if self.local.is_none() && self.publication.is_none() {
                return;
            }
        }
        out.looked(ROW, 1);
        let mut notes = Vec::new();
        if self.foreign {
            notes.push("source outside the declared registry".to_owned());
        }
        if self.missing {
            notes.push("missing or malformed archive digest".to_owned());
        }
        let waived = if let Some((note, waived)) = self.publication {
            notes.push(note);
            waived
        } else {
            false
        };
        if notes.is_empty() {
            return;
        }
        let Some(line) = self.local.or(self.first) else {
            return;
        };
        let place = Place::lines(path, LineRange::one(line)).named(key);
        if waived {
            notes.push("age exception recorded".to_owned());
            if self.local.is_none() {
                out.informational(ROW, &place);
            }
        }
        let mut finding = Finding::new(place, notes.join(", "));
        finding.at_base = vec![BaseMatch::NotThere; bases];
        out.finding(ROW, finding);
    }
}
