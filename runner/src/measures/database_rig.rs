//! Measurements from disposable test databases.

use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{BaseMatch, Finding, Reason};
use std::collections::BTreeMap;

mod calls;
mod edits;
mod isolation;
mod locks;
mod parallel;
mod plans;
mod queries;
mod recovery;
pub(super) use calls::crossing as calls_crossing;

const NAME: UnitName = UnitName("database_rig");
const CONSTRAINTS: MeasureId = MeasureId("constraint-coverage");
const COMPATIBILITY: MeasureId = MeasureId("old-release-new-schema");

pub(super) const UNIT: Database = Database;
#[derive(Debug)]
pub(super) struct Database;

impl Unit for Database {
    fn name(&self) -> UnitName {
        NAME
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            CONSTRAINTS
                | COMPATIBILITY
                | queries::ROW
                | calls::ROW
                | edits::ROW
                | parallel::ROW
                | locks::ROW
                | isolation::ROW
                | recovery::LAG
                | recovery::RESTORE
                | plans::TIME
                | plans::PAGES
                | plans::ERROR
        )
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[queries::ROW], |rows| queries::answer(view, rows));
        out.answer_due(&[calls::ROW], |rows| calls::answer(view, rows));
        out.answer_due(&[edits::ROW], |rows| edits::answer(view, rows));
        out.answer_due(&[parallel::ROW], |rows| parallel::answer(view, rows));
        out.answer_due(&[locks::ROW], |rows| locks::answer(view, rows));
        out.answer_due(&[isolation::ROW], |rows| isolation::answer(view, rows));
        for row in [plans::TIME, plans::PAGES, plans::ERROR] {
            out.answer_due(&[row], |rows| plans::answer(view, rows, row));
        }
        for row in [recovery::LAG, recovery::RESTORE] {
            out.answer_due(&[row], |rows| recovery::answer(view, rows, row));
        }
        for row in [CONSTRAINTS, COMPATIBILITY] {
            out.answer_due(&[row], |rows| pairs(view, rows, row));
        }
        Ok(())
    }
}

fn expected_bases(view: &View<'_>) -> usize {
    view.sources()
        .change
        .bases
        .as_ref()
        .map_or(1, |b| b.len().max(1))
}

fn payload<'a>(
    view: &View<'_>,
    fact: &'a crate::adapters::EvidenceFact,
) -> Result<&'a str, Reason> {
    let text = fact.text.as_deref().ok_or(Reason::ReportCut)?;
    view.work().draw(text.len() as u64)?;
    Ok(text)
}

fn pairs(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    // A finding needs either a new rule absent from every base or a
    // previously working caller paired with its own migrated test store.
    // Only a single base also has a scalar value in the adapter protocol.
    let bases = view.sources().change.bases.as_ref().map_or(0, Vec::len);
    if bases > 4 {
        return Err(Reason::TooManyBases);
    }
    let (mut total, mut covered, mut unresolved) = (0, 0, 0);
    for fact in report.facts_of(row.0) {
        let place = tool_reports::place_of(fact);
        total += 1;
        if bases <= 1 && fact.base != Some(0.0) {
            return Err(Reason::NoBaseReport);
        }
        match (fact.unit.as_deref(), fact.value) {
            (None, 1.0) => {
                let mut finding =
                    Finding::new(place, fact.text.as_deref().ok_or(Reason::ReportCut)?);
                finding.at_base = vec![BaseMatch::NotThere; bases.max(1)];
                out.finding(row, finding);
            }
            (None, 0.0) => covered += 1,
            (Some("unresolved"), 0.0) => {
                unresolved += 1;
                let reason = if row == CONSTRAINTS {
                    Reason::InconclusiveConstraint
                } else {
                    Reason::QueryNotChecked
                };
                out.unknown(row, place.gap(reason));
            }
            _ => return Err(Reason::UnknownForm),
        }
    }
    if report.done.get(row.0).is_some_and(|done| !done.is_empty())
        && report.left_out_of(row.0).next().is_none()
    {
        if row == CONSTRAINTS {
            out.completed_test(
                row,
                "constraints",
                BTreeMap::from([
                    ("new", total),
                    ("covered", covered),
                    ("unresolved", unresolved),
                ]),
            );
        } else {
            out.completed_test(
                row,
                "compatibility",
                BTreeMap::from([
                    ("total", total),
                    ("working", covered),
                    ("broken", total - covered - unresolved),
                    ("unresolved", unresolved),
                ]),
            );
        }
    }
    Ok(())
}
