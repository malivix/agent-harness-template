//! Compare local reads with the writes that reach them.
mod blocks;
mod pairs;
#[cfg(test)]
mod role_tests;
mod roles;
mod slice;
#[cfg(test)]
mod slice_tests;
mod span;
#[cfg(test)]
mod tests;
mod tramp;
#[cfg(test)]
mod tramp_tests;

use super::flow_site::ranked::{Metric, answer, function};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Reason, Value};
use pairs::{Counts, count};

pub(super) const UNIT: DataFlow = DataFlow;
const PAIRS: MeasureId = MeasureId("dep-degree");
const OUTSIDE: MeasureId = MeasureId("oviedo-data-flow");
const LIVE: MeasureId = MeasureId("live-variables-span");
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
        ROWS.contains(&row) || row == LIVE || row == Q || row == TRAMP || row == SLICE
    }
    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        tramp::read(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&ROWS, |out| {
            view.remaining(|local| answer(local, out, ROWS, count))
        });
        out.answer_due(&[LIVE], |out| {
            view.remaining(|local| answer(local, out, [LIVE], span::count))
        });
        out.answer_due(&[Q], |out| {
            view.remaining(|local| answer(local, out, [Q], roles::count))
        });
        out.answer_due(&[TRAMP], |out| {
            view.remaining(|local| tramp::answer(local, out))
        });
        out.answer_due(&[SLICE], |out| {
            view.remaining(|local| answer(local, out, [SLICE], slice::count))
        });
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
