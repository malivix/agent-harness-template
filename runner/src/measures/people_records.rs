//! The unit `people_records`. Its rows stand in `measures/people_records.toml`.

mod cache;
mod claims;
mod misses;
mod stops;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

/// The unit.
pub(super) const UNIT: PeopleRecords = PeopleRecords;

/// Observations about work from local records.
#[derive(Clone, Copy, Debug)]
pub(super) struct PeopleRecords;

impl Unit for PeopleRecords {
    fn name(&self) -> UnitName {
        UnitName("people_records")
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, misses::ROW | stops::ROW | claims::ROW | cache::ROW)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[misses::ROW], |rows| misses::answer(view, rows));
        out.answer_due(&[stops::ROW], |rows| stops::answer(view, rows));
        out.answer_due(&[claims::ROW], |rows| claims::answer(view, rows));
        out.answer_due(&[cache::ROW], |rows| cache::answer(view, rows));
        Ok(())
    }
}

fn history<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
) -> Result<&'a super::PastRuns, Reason> {
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    out.looked(row, past.runs.len() as u64);
    if past.damaged != 0 {
        return Err(Reason::PartUnread);
    }
    Ok(past)
}
