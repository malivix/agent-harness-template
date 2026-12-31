//! Code names that disappeared while instructions still refer to them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::mentions;
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{FileId, NameId, SideSet};
use crate::engine::{Project, Work};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("stale-names-in-documents");

/// A release note can name what went away.
pub(in crate::measures) fn historical(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .and_then(|part| part.to_str())
        .unwrap_or_default();
    [
        "changelog",
        "changes",
        "history",
        "release-notes",
        "releases",
        "news",
    ]
    .iter()
    .any(|name| stem.eq_ignore_ascii_case(name))
}

/// A code word has no call site. Count its declarations directly, so an unrelated
/// unresolved call cannot hide a missing name. Keep the file for a unique name.
/// An entry without a file means several declarations could be meant.
fn declarations(project: &Project, work: &Work) -> Result<HashMap<NameId, Option<FileId>>, Reason> {
    let mut names = HashMap::new();
    for file in project.records() {
        work.draw(1)?;
        for item in &file.items {
            work.draw(1)?;
            if !item.is_local {
                names
                    .entry(item.name)
                    .and_modify(|only| *only = None)
                    .or_insert(Some(file.file));
            }
        }
    }
    Ok(names)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let head = view.head();
    let current = declarations(head, work)?;
    let bases = view.bases()?;
    let old = bases
        .iter()
        .map(|base| declarations(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    let mut own = HashSet::new();
    for file in &view.sources().files {
        work.draw(1)?;
        if file.side.has(SideSet::HEAD) && file.class.may_get_finding() {
            own.insert(&*file.path);
        }
    }
    out.looked(ROW, 0);
    for doc in &view.formats()?.documents {
        work.draw(1)?;
        if !own.contains(&*doc.path) {
            continue;
        }
        out.looked(ROW, 1);
        if historical(&doc.path) {
            continue;
        }
        let mut seen = HashSet::new();
        for (lines, span) in mentions::in_doc(doc) {
            work.draw(1)?;
            let Some((name, module)) = mentions::call(&span) else {
                continue;
            };
            let Some(id) = head.find(name) else { continue };
            if current.contains_key(&id) || !seen.insert((lines, span.clone())) {
                continue;
            }
            let mut earlier = old.iter().map(|index| index.get(&id));
            if earlier.clone().all(|entry| entry.is_none()) {
                continue;
            }
            if let Some(module) = module {
                let mut files = earlier.clone().flatten().flatten();
                let mut stems = files
                    .by_ref()
                    .filter_map(|file| view.sources().file(*file)?.path.file_stem());
                if !stems.any(|stem| stem == module) {
                    continue;
                }
            }
            let place = Place::lines(&doc.path, lines).named(name);
            if !earlier.all(|entry| matches!(entry, Some(Some(_)))) {
                out.unknown(ROW, place.gap(Reason::UnclearLink));
                continue;
            }
            let mut finding =
                Finding::new(place, format!("the project no longer declares `{name}`"));
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, finding);
        }
    }
    Ok(())
}
