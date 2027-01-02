//! An isolated backlog spike need not be a persistent increase.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::{Place, Rests};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("consumer-lag-slope");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (queue, _) = tool_reports::named_place(fact)?;
        let (window, count, end, prior): (u32, usize, f64, Vec<[f64; 2]>) =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if prior.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        out.completed_test(
            ROW,
            queue,
            BTreeMap::from([("samples", count), ("window_ms", window as usize)]),
        );
        for (i, (metric, value)) in [("slope", fact.value), ("end lag", end)]
            .into_iter()
            .enumerate()
        {
            let place = Place::project().named(&format!("{queue} / {metric}"));
            let note = if i == 0 {
                format!(
                    "Median pairwise lag change in seconds per second over {window} ms. A quiet queue can appear late."
                )
            } else {
                out.informational(ROW, &place);
                format!("Lag in milliseconds at the end of the {window} ms window.")
            };
            let old = prior.iter().map(|pair| pair[i]).collect();
            out.explain(ROW, &place, note);
            out.value(ROW, place, tool_reports::series(value, old), Rests::OnPlace);
        }
    }
    Ok(())
}
