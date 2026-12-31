//! Two directional shares for an inventory and the lock files beside it.
mod identity;
mod scope;

use super::{Answers, MeasureId, Reason, View};
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Rests, Sides, Value};
use crate::engine::facts::{ChangeStatus, FileId, SideSet, SourceFile};
use crate::formats::{FormatKind, Formats, LockFile, Manifest};
use identity::Package;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("sbom-completeness");
type Set = HashSet<Package>;
type Source<'a> = (FileId, &'a SourceFile);

/// The configuration reader and the comparison accept the same identifiers.
pub(crate) fn valid_exclusion(file: &str, package: &str) -> bool {
    crate::scaffold::lock::is_inside(file)
        && Path::new(file)
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(is_report)
        && Package::parse(package).is_ok()
}

fn is_report(name: &str) -> bool {
    matches!(
        name,
        "sbom.json" | "bom.json" | "cyclonedx.json" | "spdx.json"
    ) || name.ends_with(".cdx.json")
        || name.ends_with(".spdx.json")
        || name.ends_with(".sbom.json")
}

#[derive(Default)]
struct Folder<'a> {
    reports: Vec<Source<'a>>,
    locks: Vec<Source<'a>>,
    members: scope::Members<'a>,
    module: Option<&'a Manifest>,
    gap: Option<Reason>,
}

#[derive(Default)]
struct Inventory {
    included: Set,
    excluded: Set,
}

fn registry(kind: &str, source: &str) -> bool {
    match kind {
        "cargo" => matches!(
            source,
            "registry+https://github.com/rust-lang/crates.io-index"
                | "sparse+https://index.crates.io/"
        ),
        "npm" => {
            source == "registry"
                || source.starts_with("https://registry.npmjs.org/")
                || source.starts_with("https://registry.yarnpkg.com/")
        }
        "pypi" => source.trim_end_matches('/') == "https://pypi.org/simple",
        _ => false,
    }
}

impl Inventory {
    fn add_lock(
        &mut self,
        view: &View<'_>,
        file: &SourceFile,
        lock: &LockFile,
        folder: &Folder<'_>,
    ) -> Result<(), Reason> {
        let kind = match file.path.file_name().and_then(|s| s.to_str()) {
            Some("Cargo.lock") => "cargo",
            Some("uv.lock") => "pypi",
            Some("pnpm-lock.yaml" | "package-lock.json") => "npm",
            _ => return Err(Reason::UnknownForm),
        };
        let text = view.read_text(file)?;
        let skip = scope::development(view, lock, &text, &folder.members)?;
        for (i, p) in lock.packages.iter().enumerate() {
            let Some(source) = &p.source else {
                if !p.version.is_empty() {
                    self.excluded
                        .insert(Package::new(kind, &p.name, &p.version)?);
                }
                continue;
            };
            if !registry(kind, source) {
                return Err(Reason::UnclearLink);
            }
            let key = Package::new(kind, &p.name, &p.version)?;
            if skip.contains(&i) {
                self.excluded.insert(key);
            } else {
                self.included.insert(key);
            }
        }
        Ok(())
    }

    fn go(&mut self, manifest: &Manifest, text: &str) -> Result<(), Reason> {
        // go.sum also contains earlier versions. A local replacement changes the origin.
        for line in text.lines() {
            let first = line
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches('(');
            if matches!(first, "replace" | "exclude") {
                return Err(Reason::UnclearLink);
            }
        }
        for dep in manifest.dependencies.iter().chain(&manifest.indirect) {
            self.included
                .insert(Package::new("golang", &dep.name, &dep.wanted)?);
        }
        Ok(())
    }

    fn load(
        view: &View<'_>,
        folder: &Folder<'_>,
        locks: &HashMap<&Path, &LockFile>,
    ) -> Result<Self, Reason> {
        if let Some(reason) = folder.gap {
            return Err(reason);
        }
        if folder.locks.is_empty() {
            return Err(Reason::PartUnread);
        }
        let mut inventory = Self::default();
        for &(_, file) in &folder.locks {
            if file.path.ends_with("go.mod") {
                let module = folder.module.ok_or(Reason::PartUnread)?;
                inventory.go(module, &view.read_text(file)?)?;
            } else {
                let lock = locks.get(file.path.as_ref()).ok_or(Reason::PartUnread)?;
                inventory.add_lock(view, file, lock, folder)?;
            }
        }
        inventory
            .excluded
            .retain(|p| !inventory.included.contains(p));
        Ok(inventory)
    }

    fn shares(&self, mut report: Set, omit: &Set) -> [Amount; 2] {
        report.retain(|p| !self.excluded.contains(p) && !omit.contains(p));
        let part = report.intersection(&self.included).count() as u64;
        let covered = self.included.len() - self.included.intersection(omit).count();
        [covered, report.len()].map(|whole| Amount::Share {
            part,
            whole: whole as u64,
        })
    }
}

fn folders<'a>(
    view: &'a View<'_>,
    data: &'a Formats,
    side: SideSet,
) -> Result<BTreeMap<&'a Path, Folder<'a>>, Reason> {
    let mut groups = BTreeMap::<&Path, Folder<'_>>::new();
    let mut cargo = HashSet::new();
    for (id, file) in view.sources().numbered() {
        view.work().draw(1)?;
        if !file.side.has(side) {
            continue;
        }
        let Some(folder) = file.path.parent() else {
            continue;
        };
        let Some(name) = file.path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_report(name) {
            groups.entry(folder).or_default().reports.push((id, file));
        } else if name == "go.mod"
            || (name != "go.sum" && FormatKind::of(&file.path) == Some(FormatKind::Lock))
        {
            if name == "Cargo.lock" {
                cargo.insert(folder);
            }
            groups.entry(folder).or_default().locks.push((id, file));
        }
    }

    for m in &data.manifests {
        if m.path.ends_with("go.mod")
            && let Some(group) = groups.get_mut(m.folder())
        {
            group.module = Some(m);
        }
        if m.path.ends_with("Cargo.toml")
            && let Some(name) = m.name.as_deref()
            && let Some(dir) = m.folder().ancestors().find(|p| cargo.contains(*p))
            && let Some(group) = groups.get_mut(dir)
        {
            group
                .members
                .entry(name)
                .and_modify(|previous| *previous = None)
                .or_insert(Some(m));
        }
    }
    for gap in &data.gaps {
        if gap.path.ends_with("Cargo.toml")
            && let Some(dir) = gap.path.ancestors().find(|p| cargo.contains(*p))
            && let Some(group) = groups.get_mut(dir)
        {
            group.gap = Some(gap.reason);
        }
    }
    Ok(groups)
}

type Readings = BTreeMap<Arc<Path>, Result<[Amount; 2], Reason>>;

fn read_side(
    view: &View<'_>,
    out: &mut Answers<'_>,
    side: SideSet,
    formats: &Formats,
) -> Result<Readings, Gap> {
    let folders = folders(view, formats, side).map_err(Gap::whole)?;
    let mut readings = Readings::new();
    let locks = formats.locks.iter().map(|l| (l.path.as_ref(), l)).collect();
    let mut exclusions = HashMap::<&Path, Vec<&str>>::new();
    if let Some(d) = view.optional_declarations().map_err(Gap::whole)? {
        for item in &d.inventory_exclude {
            view.work()
                .draw(item.package.len() as u64)
                .map_err(Gap::whole)?;
            exclusions
                .entry(Path::new(&item.file))
                .or_default()
                .push(&item.package);
        }
    }

    for folder in folders.values() {
        if folder.reports.is_empty() {
            continue;
        }
        let inventory = Inventory::load(view, folder, &locks);
        if inventory.is_ok() {
            for &(id, _) in &folder.locks {
                out.inspected(ROW, side, id);
            }
        }
        for &(id, file) in &folder.reports {
            let mut check = || {
                let scope = inventory.as_ref().map_err(|why| *why)?;
                if file.size > crate::engine::Limits::FILE_BYTES as u64 {
                    return Err(Reason::TooLarge);
                }
                let report = identity::report(&view.read_text(file)?)?;
                let omit = exclusions
                    .remove(file.path.as_ref())
                    .unwrap_or_default()
                    .into_iter()
                    .map(Package::parse)
                    .collect::<Result<Set, _>>()?;
                view.work().draw((report.len() + omit.len()) as u64)?;
                out.inspected(ROW, side, id);
                Ok(scope.shares(report, &omit))
            };
            readings.insert(Arc::clone(&file.path), check());
        }
    }
    Ok(readings)
}

fn previous(base: &Readings, path: &Path, index: usize) -> BaseValue {
    match base.get(path) {
        None => BaseValue::Absent,
        Some(Err(why)) => BaseValue::Unknown(*why),
        Some(Ok(shares)) => BaseValue::same(Value::exact(shares[index])),
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    out.looked(ROW, 0);
    let head = read_side(
        view,
        out,
        SideSet::HEAD,
        view.formats().map_err(Gap::whole)?,
    )?;
    if head.is_empty() {
        return Ok(());
    }
    let mut prior = Vec::new();
    for (i, formats) in view.base_formats().unwrap_or_default().iter().enumerate() {
        prior.push(read_side(view, out, SideSet::base(i), formats)?);
    }
    let changes = view.change().map_err(Gap::whole)?;
    let moved: HashSet<_> = changes
        .files
        .iter()
        .filter(|f| f.status == ChangeStatus::Renamed)
        .map(|f| f.path.as_ref())
        .collect();
    for (path, result) in head {
        let shares = match result {
            Ok(values) => values,
            Err(why) => {
                out.unknown(ROW, Gap::file(&path, why));
                continue;
            }
        };
        let guessed = moved.contains(path.as_ref());
        let place = Place {
            path: Some(Arc::clone(&path)),
            ..Place::project()
        };
        for (index, name) in ["lock covered", "inventory matched"]
            .into_iter()
            .enumerate()
        {
            let item = place.clone().named(name);
            let amount = shares[index];
            if !amount.is_defined() {
                out.unresolved_item(ROW, item.gap(Reason::Undefined));
                continue;
            }
            // Git reports renames against only the first base. Do not silently
            // turn an uncertain pairing into a newly introduced mismatch.
            let bases = prior
                .iter()
                .enumerate()
                .map(|(i, base)| {
                    if i == 0 && guessed {
                        BaseValue::Unknown(Reason::UnclearLink)
                    } else {
                        previous(base, &path, index)
                    }
                })
                .collect();
            let sides = Sides {
                head: Value::exact(amount),
                bases,
            };
            out.value(ROW, item, sides, Rests::OnPlace);
        }
    }
    Ok(())
}
