//! Measurements from disposable test databases.

use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{BaseMatch, Finding, Reason};
use std::collections::BTreeMap;

mod queries;

const NAME: UnitName = UnitName("database_rig");
const CONSTRAINTS: MeasureId = MeasureId("constraint-coverage");

pub(super) const UNIT: Database = Database;
#[derive(Debug)]
pub(super) struct Database;

impl Unit for Database {
    fn name(&self) -> UnitName {
        NAME
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, CONSTRAINTS | queries::ROW)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[queries::ROW], |rows| queries::answer(view, rows));
        out.answer_due(&[CONSTRAINTS], |rows| constraints(view, rows));
        Ok(())
    }
}

fn constraints(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, CONSTRAINTS, NAME.0)? else {
        return Ok(());
    };
    // The reader excludes a rule found at any base before emitting a pair.
    // Only a single base also has a scalar value in the adapter protocol.
    let bases = view.sources().change.bases.as_ref().map_or(0, Vec::len);
    if bases > 4 {
        return Err(Reason::TooManyBases);
    }
    let (mut total, mut covered, mut unresolved) = (0, 0, 0);
    for fact in report.facts_of(CONSTRAINTS.0) {
        let place = tool_reports::place_of(fact);
        total += 1;
        if bases <= 1 && fact.base != Some(0.0) {
            return Err(Reason::NoBaseReport);
        }
        match (fact.unit.as_deref(), fact.value) {
            (None, 1.0) => {
                let mut finding =
                    Finding::new(place, "the new constraint accepted the invalid example");
                finding.at_base = vec![BaseMatch::NotThere; bases.max(1)];
                out.finding(CONSTRAINTS, finding);
            }
            (None, 0.0) => covered += 1,
            (Some("unresolved"), 0.0) => {
                unresolved += 1;
                out.unknown(CONSTRAINTS, place.gap(Reason::InconclusiveConstraint));
            }
            _ => return Err(Reason::UnknownForm),
        }
    }
    if report
        .done
        .get(CONSTRAINTS.0)
        .is_some_and(|done| !done.is_empty())
        && report.left_out_of(CONSTRAINTS.0).next().is_none()
    {
        out.completed_test(
            CONSTRAINTS,
            "constraints",
            BTreeMap::from([
                ("new", total),
                ("covered", covered),
                ("unresolved", unresolved),
            ]),
        );
    }
    Ok(())
}
