//! Compare counts over the same period. Neither measure estimates working time.
use super::{Answers, MeasureId, View, report};
use crate::engine::answer::{Reason, Rests};
use crate::measures::trends::History;
use std::collections::{BTreeMap, HashMap};

pub(super) const ROW: MeasureId = MeasureId("owner-effort");
const MESSAGES: &str = "messages per merge";
const TOKENS: &str = "output tokens per merge";

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let period = report(view)?
        .period
        .as_ref()
        .filter(|p| p.complete && p.start < p.end)
        .ok_or(Reason::NotRecorded)?;
    let history = view.history()?;
    history.is_whole()?;
    if !history.has_lines() {
        return Err(Reason::PartialClone);
    }
    let within = period.start..period.end;
    let mut work = HashMap::new();
    let mut changes = HashMap::new();
    for (id, at, messages, tokens) in &period.slices {
        view.work().draw(1)?;
        let item = (*at, *messages, *tokens);
        if id.trim().is_empty() || work.insert(id, item).is_some_and(|prior| prior != item) {
            return Err(Reason::NotRecorded);
        }
    }
    for (id, at) in &period.merged {
        view.work().draw(1)?;
        if id.trim().is_empty() || changes.insert(id, *at).is_some_and(|prior| prior != *at) {
            return Err(Reason::NotRecorded);
        }
    }
    let count = changes
        .values()
        .filter(|time| within.contains(*time))
        .count();
    let parts = work.values().filter(|(at, _, _)| within.contains(at));
    let samples = parts.clone().count();
    if count == 0 || samples == 0 {
        return Err(Reason::NotRecorded);
    }
    out.looked(ROW, samples as u64);
    out.completed_test(
        ROW,
        "period",
        BTreeMap::from([("slices", samples), ("merged", count)]),
    );
    let denominator = f64::from(u32::try_from(count).map_err(|_size| Reason::TooLarge)?);
    let mut totals = [0.0, 0.0];
    for (_, messages, tokens) in parts {
        totals[0] += f64::from(*messages);
        totals[1] += f64::from(*tokens);
    }
    let series = History::read(ROW, view, [MESSAGES, TOKENS])?;
    for (name, total) in [MESSAGES, TOKENS].into_iter().zip(totals) {
        let now = total / denominator;
        let change = series.with_spread(ROW, name, 0.0..=9_007_199_254_740_991.0, now);
        out.estimate(
            ROW,
            (name, now),
            Rests::OnPlace,
            format!("Across {count} merges in the reported period.{change}"),
        );
    }
    Ok(())
}
