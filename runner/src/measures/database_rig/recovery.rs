//! A poll that straddles the target cannot prove a missed deadline.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::{Rests, Sides, Value};
use crate::measures::Crossing;

pub(super) const LAG: MeasureId = MeasureId("replication-lag");
pub(super) const RESTORE: MeasureId = MeasureId("restore-drill");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(row.0) {
        let place = tool_reports::place_of(fact);
        let [low, high, target]: [u64; 3] = serde_json::from_str(super::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        if low > high {
            return Err(Reason::UnknownForm);
        }
        let (crossing, decision) = if low > target {
            (Crossing::Beyond, "The limit was exceeded.")
        } else if high <= target {
            (Crossing::Within, "The limit was met.")
        } else {
            (Crossing::NotComparable, "The result is uncertain.")
        };
        let note = match (row, fact.unit.as_deref()) {
            (LAG, Some("maximum ms" | "p99 ms")) => format!(
                "Confirmation time {high} ms. Convergence lies between {low} and {high} ms. The limit is {target} ms. {decision}"
            ),
            (RESTORE, Some("mismatched tables")) => format!(
                "{high} tables differ from the backup manifest. Recovery times are unavailable."
            ),
            (RESTORE, Some("restore ms")) => {
                format!(
                    "Restoration and validation took {high} ms. The limit is {target} ms. {decision}"
                )
            }
            (RESTORE, Some("age ms")) => format!(
                "The newest restored record was {high} ms old at the incident. The limit is {target} ms. {decision}"
            ),
            _ => return Err(Reason::UnknownForm),
        };
        out.declared_result(row, &place, crossing);
        out.explain(row, &place, note);
        out.value(row, place, Sides::head(Value::count(high)), Rests::OnPlace);
    }
    Ok(())
}
