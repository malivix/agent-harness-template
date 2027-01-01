//! A completed history constrains only the operations recorded on that key.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::Finding;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("linearizability");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(ROW.0) {
        let key = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let place = tool_reports::place_of(fact);
        let operations: usize = super::decode(view, fact)?;
        let result = match fact.unit.as_deref() {
            Some("work_limit") => {
                out.unresolved_item(ROW, place.gap(Reason::WorkLimit));
                "work_limit"
            }
            Some("too_many_operations") => {
                out.unresolved_item(ROW, place.gap(Reason::TooLarge));
                "too_many_operations"
            }
            Some("impossible") => {
                out.finding(ROW,Finding::new(place,"No ordering of these reads and writes respects the recorded start and finish times."));
                "impossible"
            }
            Some("consistent") => "consistent",
            _ => return Err(Reason::UnknownForm),
        };
        out.completed_test(
            ROW,
            key,
            BTreeMap::from([("operations", operations), (result, 1)]),
        );
    }
    Ok(())
}
