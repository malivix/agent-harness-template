//! Compare root buffer deltas, preserving execution and estimate units.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::PageGrowth;
use crate::engine::answer::{Amount, BaseValue, Rests, Sides, Value};

pub(super) const ERROR: MeasureId = MeasureId("planner-q-error");
pub(super) const PAGES: MeasureId = MeasureId("pages-per-row");
pub(super) const TIME: MeasureId = MeasureId("query-time");

fn value(n: f64) -> Value {
    Value::exact(Amount::Number(n))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(row.0) {
        let place = tool_reports::place_of(fact);
        if fact.unit.as_deref() == Some("unresolved") {
            let reason = if row == PAGES {
                Reason::NoBaseReport
            } else {
                Reason::Undefined
            };
            out.unresolved_item(row, place.gap(reason));
            continue;
        }
        let text = fact.text.as_deref().ok_or(Reason::ReportCut)?;
        view.work().draw(text.len() as u64)?;
        let mut bases = Vec::new();
        let explanation = match row {
            PAGES => {
                let data: PageGrowth =
                    serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
                let expected = view
                    .sources()
                    .change
                    .bases
                    .as_ref()
                    .map_or(1, |b| b.len().max(1));
                if data.previous.len() != expected {
                    return Err(Reason::NoBaseReport);
                }
                bases.extend(data.previous.into_iter().map(|n| BaseValue::same(value(n))));
                let [small, large] = data.sizes;
                let [[hits, reads, rows], [later_hits, later_reads, later_rows]] =
                    data.observations;
                let note = if data.aggregate {
                    out.informational_by_default(row, &place);
                    " Aggregate query is exempt."
                } else {
                    ""
                };
                format!(
                    "Change in blocks per returned row. At {small} rows, {hits} hits and {reads} reads returned {rows}. At {large}, {later_hits} hits and {later_reads} reads returned {later_rows}.{note}"
                )
            }
            TIME => {
                let advice = match fact.unit.as_deref() {
                    Some("background") if fact.value <= 1000.0 => {
                        out.informational_by_default(row, &place);
                        "Within the background guideline."
                    }
                    Some("background") => "Above the one second background guideline.",
                    Some("interactive") if fact.value > 100.0 => "Look for a faster query.",
                    Some("interactive") if fact.value > 50.0 => "Check whether the delay matters.",
                    Some("interactive") => "Within the interactive guideline.",
                    _ => return Err(Reason::UnknownForm),
                };
                format!("{} ms. {text} {advice}", fact.value)
            }
            ERROR => text.to_owned(),
            _ => return Err(Reason::UnknownForm),
        };
        out.explain(row, &place, explanation);
        out.value(
            row,
            place,
            Sides {
                head: value(fact.value),
                bases,
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
