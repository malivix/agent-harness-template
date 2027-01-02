//! Compare local reads with the writes that reach them.
mod blocks;
mod pairs;
mod repeat;
#[cfg(test)]
mod repeat_tests;
#[cfg(test)]
mod role_tests;
mod roles;
mod slice;
#[cfg(test)]
mod slice_tests;
mod span;
pub(super) mod state;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod tests;
mod tramp;
#[cfg(test)]
mod tramp_tests;

use super::flow_site::ranked::{Metric, answer, function};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Reason, Value};
use crate::engine::facts::{FileId, SourceLanguage};
use crate::engine::{Project, Work};
use pairs::{Counts, count};
use std::collections::HashSet;

pub(super) const UNIT: DataFlow = DataFlow;
const PAIRS: MeasureId = MeasureId("dep-degree");
const OUTSIDE: MeasureId = MeasureId("oviedo-data-flow");
const LIVE: MeasureId = MeasureId("live-variables-span");
const REPEAT: MeasureId = MeasureId("repeated-check-downward");
const STATE: MeasureId = MeasureId("changeable-state");
const SLICE: MeasureId = MeasureId("slice-cohesion");
const TRAMP: MeasureId = MeasureId("tramp-data");
const Q: MeasureId = MeasureId("chapin-q");
const ROWS: [MeasureId; 2] = [PAIRS, OUTSIDE];

#[derive(Clone, Copy, Debug)]
pub(super) struct DataFlow;
impl Unit for DataFlow {
    fn name(&self) -> UnitName {
        UnitName("data_flow")
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row)
            || row == LIVE
            || row == Q
            || row == TRAMP
            || row == SLICE
            || row == REPEAT
            || row == STATE
    }
    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        tramp::read(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let mut run =
            |rows: &[MeasureId], read: fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>| {
                out.answer_due(rows, |out| view.remaining(|local| read(local, out)));
            };
        run(&ROWS, |v, rows| answer(v, rows, ROWS, count));
        run(&[LIVE], |v, rows| answer(v, rows, [LIVE], span::count));
        run(&[Q], |v, rows| answer(v, rows, [Q], roles::count));
        run(&[TRAMP], tramp::answer);
        run(&[SLICE], |v, rows| answer(v, rows, [SLICE], slice::count));
        run(&[REPEAT], repeat::answer);
        run(&[STATE], state::answer);
        Ok(())
    }
}

impl Metric for Counts {
    fn value(&self, row: MeasureId) -> Value {
        Value::count(if row == PAIRS {
            self.pairs
        } else {
            self.outside
        })
    }
    fn detail(&self, row: MeasureId) -> Option<String> {
        if row != OUTSIDE {
            return None;
        }
        let noun = if self.outside == 1 {
            "definition"
        } else {
            "definitions"
        };
        Some(format!(
            "{} control flow edges, {} outside {noun}",
            self.edges, self.outside
        ))
    }
}

fn complete(view: &View<'_>, earlier: &[crate::engine::Project]) -> bool {
    view.all_files_available()
        && std::iter::once(view.head()).chain(earlier).all(|p| {
            p.settings().gaps.is_empty()
                && p.unkept().is_empty()
                && p.records().iter().all(|r| r.gaps.is_empty())
        })
}

/// Files where a declaration or import can replace a builtin.
fn shadows(builtin: &str, project: &Project, work: &Work) -> Result<HashSet<FileId>, Reason> {
    let mut files = HashSet::new();
    let mut packages = HashSet::new();
    let Some(symbol) = project.names().find(builtin) else {
        return Ok(files);
    };
    let directory = |id| {
        project
            .sources()
            .file(id)
            .and_then(|f| f.path.parent())
            .ok_or(Reason::PartUnread)
    };
    for r in project.records() {
        work.draw((1 + r.items.len() + r.import_names.len() + r.imports.len()) as u64)?;
        if r.items
            .iter()
            .any(|item| item.name == symbol && item.owner.is_none())
        {
            files.insert(r.file);
            if r.language == SourceLanguage::Go {
                packages.insert(directory(r.file)?);
            }
        }
        if r.import_names
            .iter()
            .any(|entry| entry.here == symbol || project.name(entry.name) == "*")
            || r.imports.iter().any(|entry| entry.here == Some(symbol))
        {
            files.insert(r.file);
        }
    }
    for r in project.records() {
        if r.language == SourceLanguage::Go && packages.contains(directory(r.file)?) {
            files.insert(r.file);
        }
    }
    Ok(files)
}
