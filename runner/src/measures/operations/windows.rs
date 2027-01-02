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
const LEAD: MeasureId = MeasureId("lead-time-frequency");
const FAILED: MeasureId = MeasureId("change-fail-rate");
const RECOVERY: MeasureId = MeasureId("failed-deploy-recovery");
const WAIT: MeasureId = MeasureId("ci-wait-time");
const RED: MeasureId = MeasureId("broken-main-time");
const ALERTS: MeasureId = MeasureId("alert-precision-recall");
const CANARY: MeasureId = MeasureId("canary-evidence");
const FRESH: MeasureId = MeasureId("bounded-staleness");
const LAPLACE: MeasureId = MeasureId("laplace-trend");
const GO: MeasureId = MeasureId("exponential-growth-models");
const POWER: MeasureId = MeasureId("log-power-growth-models");
const QUALITY: MeasureId = MeasureId("forecast-quality");
pub(super) const ROWS: &[MeasureId] = &[
    LAPLACE, GO, POWER, QUALITY, ALERTS, CANARY, FRESH, LEAD, FAILED, RECOVERY, WAIT, RED,
    RESPONSES, BURN, UP, CACHE,
];
const COUNTERS: &[&str] = &[
    "window_ms",
    "forecasts",
    "matched",
    "alerts",
    "events",
    "new_failures",
    "old_failures",
    "new_requests",
    "old_requests",
    "share_ppm",
    "first_crossing",
    "replicas",
    "read",
    "write",
    "versions",
    "deployments",
    "changes",
    "failed_deployments",
    "rework",
    "unresolved",
    "completed",
    "pending",
    "goal_s",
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

fn interval(name: &str, counts: &BTreeMap<String, u32>, detail: &str) -> Result<String, Reason> {
    let field = if name.contains(" / failed / ") {
        "failed_deployments"
    } else {
        "rework"
    };
    let count = |key: &str| {
        counts
            .get(key)
            .copied()
            .map(f64::from)
            .ok_or(Reason::ReportCut)
    };
    let (lo, hi) = crate::measures::mutation::wilson(count(field)?, count("deployments")?);
    Ok(format!("{detail} 95% Wilson interval [{lo:.4}, {hi:.4}]."))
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
            (RESPONSES | CACHE | LEAD | FAILED | RECOVERY | RED | ALERTS | GO | POWER, None) => {
                if row == FAILED {
                    detail = interval(name, &counts, &detail)?;
                }
                let upper = if matches!(row, RESPONSES | CACHE | FAILED)
                    || name.contains(" / red share / ")
                    || name.contains(" precision / ")
                    || name.contains(" recall / ")
                {
                    1.0
                } else {
                    f64::from(u32::MAX)
                };
                let history = trends::History::read(row, view, [name])?;
                detail.push_str(&history.with_spread(row, name, 0.0..=upper, fact.value));
            }
            (WAIT, Some(over)) => {
                if counts.get("pending") == Some(&0) && old.iter().all(Option::is_some) {
                    out.declared_result(row, &place, crossing(over));
                } else {
                    out.incomplete_comparison(row, &place);
                    detail.push_str(" A window is incomplete. No comparison is available.");
                }
            }
            (LAPLACE, None) => {}
            (WAIT | UP | CANARY, None) => out.informational(row, &place),
            (CANARY, Some(flag)) if name.ends_with(" / peak log evidence") => {
                out.log_factor(row, &place, crossing(flag));
            }
            (CANARY | QUALITY, Some(flag)) => out.derived_result(row, &place, crossing(flag)),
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
            (UP | FRESH, Some(outside)) => out.declared_result(row, &place, crossing(outside)),
            _ => return Err(Reason::UnknownForm),
        }
        out.explain(row, &place, detail);
        out.value(row, place, series(fact.value, old), Rests::OnPlace);
    }
    Ok(())
}
