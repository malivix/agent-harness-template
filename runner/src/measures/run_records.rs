//! The unit `run_records`: what past runs, reviews and reports say about the checks themselves. Its
//! rows stand in `measures/run_records.toml`.
//!
//! The runs come from the ledger, and a run cannot be repeated. So what an older record does not say
//! stays unknown: no row takes a missing field for 0.

mod handed_over;
mod line_bits;
mod times;
mod trials;

use super::{Answers, MeasureId, PastRuns, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::FileText;

/// The unit.
pub(super) const UNIT: RunRecords = RunRecords;

const NAME: &str = "run_records";

/// Answers the seven rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct RunRecords;

/// One row: its name and its answer. An error of a row is a gap of that row alone.
type Answer = fn(&View<'_>, &PastRuns, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (times::WAIT, times::wait),
    (times::SPAN, times::span),
    (times::BUILD, times::build),
    (handed_over::DONE, handed_over::done),
    (handed_over::REVIEW, handed_over::review),
    (line_bits::ROW, line_bits::answer),
    (trials::ROW, trials::answer),
];

impl Unit for RunRecords {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        line_bits::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let past = view.runs()?.past.as_ref().map_err(|reason| *reason);
        for &(row, answer) in ROWS {
            if !out.is_due(row) {
                continue;
            }
            out.looked(row, 0);
            if let Err(reason) = past.and_then(|past| answer(view, past, out)) {
                out.unknown(row, Gap::whole(reason));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
