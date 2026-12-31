//! Compare only packages that were absent from the direct requirements of all bases.
use super::{
    Answers, BaseValue, MeasureId, NAME, Place, Readings, Reason, SideSet, Sides, View, days,
};
use crate::engine::answer::{LineRange, Rests};
use crate::formats::{FormatKind, Formats, ManifestKind};
use crate::measures::registry_name;
use cargo_metadata::semver::{Version, VersionReq};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const ROW: MeasureId = MeasureId("version-from-memory");

fn registry(kind: ManifestKind) -> &'static str {
    match kind {
        ManifestKind::Cargo => "cargo",
        ManifestKind::Npm => "npm",
        ManifestKind::Python => "pypi",
        ManifestKind::GoModule => "golang",
    }
}

fn matches(kind: ManifestKind, wanted: &str, version: &str) -> bool {
    let wanted = wanted.trim();
    match kind {
        ManifestKind::Cargo => VersionReq::parse(wanted).is_ok_and(|requirement| {
            Version::parse(version).is_ok_and(|candidate| requirement.matches(&candidate))
        }),
        ManifestKind::GoModule => wanted == version,
        ManifestKind::Python => {
            wanted.is_empty()
                || wanted
                    .strip_prefix("==")
                    .is_some_and(|pin| pin.trim() == version)
        }
        ManifestKind::Npm => {
            if wanted == version {
                return true;
            }
            if !wanted.starts_with(['^', '~']) || Version::parse(&wanted[1..]).is_err() {
                return false;
            }
            VersionReq::parse(wanted)
                .is_ok_and(|r| Version::parse(version).is_ok_and(|v| r.matches(&v)))
        }
    }
}

mod declarations;
mod locks;
pub(super) mod words;
use crate::engine::Work;
use locks::Index;

#[derive(Default)]
struct Choices {
    selected: BTreeMap<Place, (String, Arc<Path>)>,
    gaps: Vec<crate::engine::answer::Gap>,
}

impl Choices {
    fn keys(&self) -> Vec<String> {
        self.selected
            .values()
            .map(|pair| pair.0.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

fn selected(head: &Formats, bases: &[Formats], work: &Work) -> Result<Choices, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut counts = BTreeMap::new();
    for data in bases {
        let mut existing = BTreeSet::new();
        for m in &data.manifests {
            work.draw(1 + m.dependencies.len() as u64)?;
            for d in &m.dependencies {
                if !d.is_local {
                    existing.insert(registry_name(registry(m.kind), &d.name)?);
                }
            }
        }
        for name in existing {
            *counts.entry(name).or_insert(0_usize) += 1;
        }
    }
    let index = Index::new(head, work)?;
    let mut result = Choices::default();
    for m in &head.manifests {
        work.draw(1 + m.dependencies.len() as u64)?;
        let lock = index.direct(m, work);
        for d in &m.dependencies {
            if d.is_local {
                continue;
            }
            let name = registry_name(registry(m.kind), &d.name)?;
            let place = Place::lines(&m.path, LineRange::one(d.line));
            if let Some(&known) = counts.get(&name) {
                if known != bases.len() {
                    result.gaps.push(place.gap(Reason::UnclearLink));
                }
                continue;
            }
            work.draw(d.wanted.len() as u64)?;
            let Ok(resolved) = &lock else {
                result.gaps.push(place.gap(Reason::UnclearLink));
                continue;
            };
            match resolved.key(m, &name, d) {
                Ok(key) => {
                    result
                        .selected
                        .insert(place.named(&key), (key, Arc::clone(resolved.path)));
                }
                Err(reason) => result.gaps.push(place.gap(reason)),
            }
        }
    }
    Ok(result)
}

/// Exact versions needed to check only new direct declarations.
pub(crate) fn new_items(head: &Formats, bases: &[Formats], tokens: u64) -> Vec<String> {
    let limits = crate::engine::Limits::gate();
    let steps = tokens
        .saturating_mul(limits.steps_per_token)
        .saturating_add(100_000);
    let work = Work::new(steps, None, crate::engine::facts::FactSet::ALL);
    selected(head, bases, &work).map_or_else(|_err| Vec::new(), |selection| selection.keys())
}

fn inspect(
    row: MeasureId,
    view: &View<'_>,
    out: &mut Answers<'_>,
    side: SideSet,
    formats: &Formats,
) -> Result<(), Reason> {
    let is_manifest = |path: &Path| FormatKind::of(path) == Some(FormatKind::Manifest);
    if let Some(gap) = formats.gaps.iter().find(|g| is_manifest(&g.path)) {
        return Err(gap.reason);
    }
    for (id, file) in view.sources().numbered() {
        if file.side.has(side) && is_manifest(&file.path) {
            let text = view.read_text(file)?;
            if file.path.ends_with("go.mod") {
                super::packages::validate(view, &file.path, &text)?;
            } else {
                declarations::validate(&file.path, &text)?;
            }
            out.inspected(row, side, id);
        }
    }
    Ok(())
}

fn check_locks(
    row: MeasureId,
    view: &View<'_>,
    out: &mut Answers<'_>,
    head: &Formats,
    choices: &Choices,
) -> BTreeMap<Arc<Path>, Result<(), Reason>> {
    let owners: BTreeMap<_, _> = head
        .manifests
        .iter()
        .filter(|m| m.path.ends_with("package.json"))
        .map(|m| (m.folder(), m.name.as_deref().unwrap_or_default()))
        .collect();
    let mut checked = BTreeMap::new();
    let files = view.indexed_files(SideSet::HEAD);
    for (_, path) in choices.selected.values() {
        if checked.contains_key(path) {
            continue;
        }
        let mut check = || {
            let &(id, file) = files.get(path.as_ref()).ok_or(Reason::PartUnread)?;
            let text = view.read_text(file)?;
            super::packages::validate(view, path, &text)?;
            if path.ends_with("package-lock.json") {
                let folder = path.parent().ok_or(Reason::UnclearLink)?;
                let owner = owners.get(folder).ok_or(Reason::UnclearLink)?;
                declarations::npm_lock(&text, owner)?;
            } else if path.ends_with("pnpm-lock.yaml") {
                let input = crate::formats::FormatFile { path, text: &text };
                crate::formats::check_install_names(&input, view.work())?;
            }
            out.inspected(row, SideSet::HEAD, id);
            Ok::<_, Reason>(())
        };
        checked.insert(Arc::clone(path), check());
    }
    checked
}

fn checked(row: MeasureId, view: &View<'_>, out: &mut Answers<'_>) -> Result<Choices, Reason> {
    out.looked(row, 0);
    let head = view.formats()?;
    let bases = view.base_formats()?;
    inspect(row, view, out, SideSet::HEAD, head)?;
    for (i, base) in bases.iter().enumerate() {
        inspect(row, view, out, SideSet::base(i), base)?;
    }
    let choices = selected(head, bases, view.work())?;
    for gap in &choices.gaps {
        out.unresolved_item(row, gap.clone());
    }
    Ok(choices)
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let choices = checked(ROW, view, out)?;
    if choices.selected.is_empty() {
        return Ok(());
    }
    let bases = view.base_formats()?;
    let checked = check_locks(ROW, view, out, view.formats()?, &choices);
    let history = Readings::from(view.evidence(NAME.0)?, ROW, &choices.keys())?;
    let reasons = answers(view, ROW, Some(history.date()))?;
    for (place, (key, path)) in choices.selected {
        if let Some(Err(reason)) = checked.get(&path) {
            out.unresolved_item(ROW, place.gap(*reason));
            continue;
        }
        view.work().draw(1)?;
        let record = match history.get(&key) {
            Ok(entry) => entry,
            Err(reason) => {
                out.unresolved_item(ROW, place.gap(reason));
                continue;
            }
        };
        out.looked(ROW, 1);
        let mut explanation = record.description();
        if reasons.contains(key.as_str()) {
            out.informational(ROW, &place);
            explanation.push_str(", reason already recorded");
        }
        out.explain(ROW, &place, explanation);
        out.value(
            ROW,
            place,
            Sides {
                head: days(record.value),
                bases: vec![BaseValue::Absent; bases.len()],
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}

fn answers<'a>(
    view: &View<'a>,
    row: MeasureId,
    origin: Option<&str>,
) -> Result<BTreeSet<&'a str>, Reason> {
    let mut accepted = BTreeSet::new();
    if let Some(date) = origin
        && let Some(entries) = view.optional_declarations()?
    {
        for entry in &entries.allowed {
            view.work().draw(1)?;
            if entry.row == row.0
                && !entry.reason.trim().is_empty()
                && entry
                    .until
                    .as_deref()
                    .is_none_or(|d| crate::adapters::release_day(d).is_ok() && d >= date)
            {
                accepted.insert(entry.place.as_str());
            }
        }
    }
    Ok(accepted)
}
