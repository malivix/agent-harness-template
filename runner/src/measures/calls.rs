//! Comparisons between declared parameters and the product calls of a function.
mod again;
mod arguments;
mod ban;
mod collapse;
mod complexity;
mod coupling;
mod density;
mod flow;
pub(super) mod forward;
mod glass;
mod meaning;
mod options;
mod parameters;
mod series;
mod swap;

use super::{Answers, MeasureId, Unit, UnitName, View, cases::Choices, changed};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason};
use crate::engine::facts::{
    FileRecord, FileText, Function, FunctionFlags, Link, NameId, PathClass, RowRef, Visibility,
};
use crate::engine::{Notes, Project, Work};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const UNIT: Calls = Calls;
#[derive(Debug)]
pub(super) struct Calls;
const NAME: UnitName = UnitName("calls");
const CONSTANT: MeasureId = MeasureId("never-varying-parameter");
const OPTIONS: MeasureId = MeasureId("used-share-of-options");
const ROWS: [MeasureId; 2] = [CONSTANT, OPTIONS];

impl Unit for Calls {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row)
            || row == swap::ROW
            || row == again::ROW
            || row == glass::ROW
            || row == flow::ROW
            || row == density::ROW
            || row == series::ROW
            || row == forward::ROW
            || row == meaning::ROW
            || row == coupling::ROW
            || row == ban::ROW
            || row == collapse::ROW
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        parameters::read(file, notes)?;
        glass::note(file, notes)?;
        flow::note(file, notes)?;
        density::note(file, notes)?;
        series::note(file, notes)?;
        forward::note(file, notes)?;
        meaning::note(file, notes)?;
        coupling::note(file, notes)?;
        ban::note(file, notes)?;
        collapse::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[swap::ROW], |rows| swap::answer(view, rows));
        out.answer_due(&[again::ROW], |rows| again::answer(view, rows));
        out.answer_due(&[glass::ROW], |rows| {
            complexity::answer::<glass::Glass>(view, rows)
        });
        out.answer_due(&[flow::ROW], |rows| {
            complexity::answer::<flow::Flows>(view, rows)
        });
        out.answer_due(&[density::ROW], |rows| density::answer(view, rows));
        out.answer_due(&[series::ROW], |rows| series::answer(view, rows));
        out.answer_due(&[forward::ROW], |rows| forward::answer(view, rows));
        out.answer_due(&[meaning::ROW], |rows| meaning::answer(view, rows));
        out.answer_due(&[coupling::ROW], |rows| coupling::answer(view, rows));
        out.answer_due(&[ban::ROW], |rows| ban::answer(view, rows));
        out.answer_due(&[collapse::ROW], |rows| collapse::answer(view, rows));
        out.answer_due(&ROWS, |rows| answer(view, rows));
        Ok(())
    }
}

#[derive(Hash, Eq, PartialEq, PartialOrd, Ord, Clone)]
struct Key {
    path: Arc<Path>,
    function: NameId,
    parameter: Option<NameId>,
}

#[derive(Default)]
struct Evidence {
    hits: Vec<(Key, Place, String)>,
    open: std::collections::BTreeMap<Key, Gap>,
    examined: u64,
}

struct Target<'a> {
    record: &'a FileRecord,
    notes: &'a [crate::engine::facts::Note],
    function: &'a Function,
    key: Key,
    calls: &'a [RowRef],
    project: &'a Project,
}

impl Target<'_> {
    fn place(&self) -> Place {
        Place::lines(&self.key.path, self.function.lines)
            .named(self.project.name(self.key.function))
    }
    fn visible(&self) -> bool {
        self.record.items[self.function.item as usize].visibility == Visibility::Public
    }
}

fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let bases = view.bases()?;
    let head = view.head();
    let mut scans = Vec::new();
    for project in std::iter::once(head).chain(bases) {
        scans.push(arguments::Scan::new(project, work)?);
    }
    for row in ROWS {
        if !out.is_due(row) {
            continue;
        }
        let mut old = Vec::new();
        for scan in &scans[1..] {
            let mut evidence = scan.inspect(row, work)?;
            let rename = |mut key: Key| {
                if let Some(new) = moves.get(key.path.as_ref()) {
                    key.path = Arc::clone(new);
                }
                key
            };
            let hits = evidence
                .hits
                .drain(..)
                .map(|(key, _, _)| rename(key))
                .collect::<HashSet<_>>();
            let open = evidence
                .open
                .into_iter()
                .map(|(k, g)| (rename(k), g))
                .collect::<HashMap<_, _>>();
            old.push((hits, open));
        }
        let current = scans[0].inspect(row, work)?;
        out.looked(row, current.examined);
        for (key, place, text) in current.hits {
            if row == OPTIONS && !touches(view, &key, place.lines) {
                continue;
            }
            let mut hit = Finding::new(place, text);
            for (known, uncertain) in &old {
                let base = if let Some(gap) = uncertain.get(&Key {
                    parameter: None,
                    ..key.clone()
                }) {
                    BaseMatch::NotKnown(gap.clone())
                } else {
                    BaseMatch::from(known.contains(&key))
                };
                hit.at_base.push(base);
            }
            out.finding(row, hit);
        }
        for (key, gap) in current.open {
            if touches(view, &key, gap.lines)
                || !old.iter().all(|(_, open)| open.contains_key(&key))
            {
                out.unknown(row, gap);
            }
        }
        if scans.iter().all(|scan| scan.complete) && view.all_files_available() {
            out.weighed(row);
        }
    }
    Ok(())
}

/// Visit each function token once, in the innermost function that owns it.
/// Advancing through the spans in source order keeps nested bodies separate.
fn owned_tokens<'a>(
    code: &'a crate::measures::marks::code::Code<'_>,
) -> impl Iterator<Item = (u32, u32)> + 'a {
    code.tokens_with_owner()
        .filter_map(|(token, owner)| Some((token, owner?)))
}

pub(super) fn products(
    project: &Project,
) -> impl Iterator<Item = Result<(&Arc<Path>, &FileRecord), Reason>> {
    project
        .records()
        .iter()
        .filter_map(|record| match project.sources().file(record.file) {
            Some(file) if file.class == PathClass::Product => Some(Ok((&file.path, &**record))),
            None => Some(Err(Reason::PartUnread)),
            Some(_) => None,
        })
}

/// Remap earlier occurrences and doubts to their paths on this side.
pub(super) fn previous<K: Eq + std::hash::Hash, T>(
    hits: Vec<(K, T)>,
    open: impl IntoIterator<Item = (K, Gap)>,
    moved: impl Fn(K) -> K,
) -> (changed::Pool<K>, HashMap<K, Gap>) {
    let mut pool = changed::Pool::new();
    for (key, _) in hits {
        pool.add(moved(key));
    }
    let gaps = open
        .into_iter()
        .map(|(key, gap)| (moved(key), gap))
        .collect();
    (pool, gaps)
}

/// A known match wins. A missing match needs complete evidence about the target.
pub(super) fn at_base(known: BaseMatch, open: Option<&Gap>) -> BaseMatch {
    match (known, open) {
        (BaseMatch::NotThere, Some(gap)) => BaseMatch::NotKnown(gap.clone()),
        (other, _) => other,
    }
}

fn touches(view: &View<'_>, key: &Key, lines: Option<LineRange>) -> bool {
    changed::change_of(view.sources(), &key.path)
        .is_some_and(|change| lines.is_none_or(|range| change.touches(range)))
}

#[cfg(test)]
mod tests;
