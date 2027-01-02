//! The unit `people_records`. Its rows stand in `measures/people_records.toml`.

mod cache;
mod calibration;
mod claims;
mod clients;
mod discoveries;
mod efforts;
mod episodes;
pub(super) use episodes::test_result;
mod loops;
mod misses;
mod scope;
mod stops;
mod trials;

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

    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        super::tests::expected_positions(file, notes)
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            misses::ROW
                | stops::ROW
                | claims::ROW
                | cache::ROW
                | efforts::ROW
                | episodes::RED
                | episodes::ORIGIN
                | loops::ROW
                | trials::ROW
                | calibration::ROW
                | discoveries::LEFT
                | clients::ROW
                | scope::ROW
                | discoveries::BEFORE
        )
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[misses::ROW], |rows| misses::answer(view, rows));
        out.answer_due(&[stops::ROW], |rows| stops::answer(view, rows));
        out.answer_due(&[claims::ROW], |rows| claims::answer(view, rows));
        out.answer_due(&[cache::ROW], |rows| cache::answer(view, rows));
        out.answer_due(&[efforts::ROW], |rows| efforts::answer(view, rows));
        out.answer_due(&[episodes::RED, episodes::ORIGIN], |rows| {
            episodes::answer(view, rows)
        });
        out.answer_due(&[loops::ROW], |rows| loops::answer(view, rows));
        out.answer_due(&[calibration::ROW], |rows| calibration::answer(view, rows));
        out.answer_due(&[discoveries::LEFT], |rows| discoveries::left(view, rows));
        out.answer_due(&[discoveries::BEFORE], |rows| {
            discoveries::before(view, rows)
        });
        // Optional joins and resampling cannot invalidate earlier observations.
        out.answer_due(&[scope::ROW], |rows| {
            view.remaining(|local| scope::answer(local, rows))
        });
        out.answer_due(&[clients::ROW], |rows| {
            view.remaining(|local| clients::answer(local, rows))
        });
        out.answer_due(&[trials::ROW], |rows| {
            view.remaining(|local| trials::answer(local, rows))
        });
        Ok(())
    }
}

pub(super) fn report<'a>(view: &View<'a>) -> Result<&'a crate::ledger::work::Report, Reason> {
    view.runs()?
        .past
        .as_ref()
        .map_err(|why| *why)?
        .work_report
        .as_ref()
        .map_err(|why| *why)
}

fn session<'a>(view: &View<'a>) -> Result<&'a crate::ledger::work::Session, Reason> {
    let session = report(view)?
        .session
        .as_ref()
        .filter(|s| s.complete)
        .ok_or(Reason::NotRecorded)?;
    checked(view, &session.tree)?;
    Ok(session)
}

pub(super) fn checked(view: &View<'_>, tree: &str) -> Result<(), Reason> {
    let past = view.runs()?.past.as_ref().map_err(|why| *why)?;
    if tree.trim().is_empty()
        || !past
            .states
            .iter()
            .any(|(key, id)| key == "HEAD" && id == tree)
        || past.states.iter().any(|(key, _)| key == "open files")
    {
        return Err(Reason::OtherTree);
    }
    Ok(())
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

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// These observations belong to the current session on a change with a single merge base.
fn current(place: crate::engine::answer::Place, text: &str) -> crate::engine::answer::Finding {
    let mut finding = crate::engine::answer::Finding::new(place, text);
    finding
        .at_base
        .push(crate::engine::answer::BaseMatch::NotThere);
    finding
}
