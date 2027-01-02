//! Separate one response score, paired error windows and time or request availability.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::{Amount, BaseValue, Rests, Sides, Value};
use crate::measures::{Crossing, trends};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const RESPONSES: MeasureId = MeasureId("apdex");
const BURN: MeasureId = MeasureId("error-budget-burn");
const UP: MeasureId = MeasureId("availability-mttr");
const CACHE: MeasureId = MeasureId("cache-hit-ratio");
pub(super) const ROWS: &[MeasureId] = &[RESPONSES, BURN, UP, CACHE];
const COUNTERS: &[&str] = &[
    "window_ms",
    "hits",
    "misses",
    "target_ms",
    "satisfied",
    "tolerating",
    "errors",
    "total",
    "goal_ppm",
    "budget_ppm",
    "period_ms",
    "recent_ms",
    "bad",
    "recent_bad",
    "recent_total",
    "exposure_ms",
    "down_ms",
    "failures",
    "open",
    "failed",
    "requests",
];
type Payload = (
    BTreeMap<String, u32>,
    bool,
    Option<bool>,
    String,
    Vec<Option<f64>>,
);

fn series(now: f64, old: Vec<Option<f64>>) -> Sides {
    let value = |number| Value::exact(Amount::Number(number));
    let bases = old
        .into_iter()
        .map(|one| {
            one.map_or(BaseValue::Unknown(Reason::NotRecorded), |n| {
                BaseValue::same(value(n))
            })
        })
        .collect();
    Sides {
        head: value(now),
        bases,
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let facts = tool_reports::observations(view, out, row, NAME.0)?.collect::<Vec<_>>();
    for &fact in &facts {
        let (name, place) = tool_reports::named_place(fact)?;
        let (service, _) = name.split_once(" / ").ok_or(Reason::UnknownForm)?;
        let (counts, known, over, mut detail, old): Payload =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if old.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        let reported = COUNTERS
            .iter()
            .filter_map(|&key| Some((key, *counts.get(key)? as usize)))
            .collect();
        out.completed_test(row, service, reported);
        if !known {
            out.unresolved_item(row, place.gap(Reason::NotRecorded));
            continue;
        }
        let crossing = |b| {
            if b {
                Crossing::Beyond
            } else {
                Crossing::Within
            }
        };
        match (row, over) {
            (RESPONSES | CACHE, None) => {
                let history = trends::History::read(row, view, [name])?;
                detail.push_str(&history.with_spread(row, name, 0.0..=1.0, fact.value));
            }
            (BURN, Some(both)) => {
                let [a, b] = facts.as_slice() else {
                    return Err(Reason::ReportCut);
                };
                if let Some(limit) =
                    out.paired_result(row, &place, [a.value, b.value], crossing(both))
                {
                    detail = format!("{detail} Project rule for both windows is {limit}.");
                } else {
                    detail.push_str(" Both windows must exceed that rate.");
                }
            }
            (UP, Some(outside)) => out.declared_result(row, &place, crossing(outside)),
            (UP, None) => out.informational(row, &place),
            _ => return Err(Reason::UnknownForm),
        }
        out.explain(row, &place, detail);
        out.value(row, place, series(fact.value, old), Rests::OnPlace);
    }
    Ok(())
}
