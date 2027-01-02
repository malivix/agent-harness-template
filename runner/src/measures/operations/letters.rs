//! Keep the denominator and handler version on each side of the comparison.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::Rests;
use crate::measures::mutation::wilson;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("dead-letter-share");
type Counts = (String, u32, u32);

fn describe((version, part, total): &Counts) -> (f64, f64, String) {
    let (low, high) = wilson(f64::from(*part), f64::from(*total));
    (
        low,
        high,
        format!("{version} set aside {part} of {total}, 95% Wilson interval [{low:.4}, {high:.4}]"),
    )
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (handler, _) = name.split_once(" / ").ok_or(Reason::UnknownForm)?;
        let (window, series): (u32, Vec<Counts>) =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        let Some((now, prior)) = series.split_first() else {
            return Err(Reason::ReportCut);
        };
        if prior.len() != tool_reports::expected_bases(view)
            || series.iter().any(|(_, a, b)| *b == 0 || a > b)
        {
            return Err(Reason::NoBaseReport);
        }
        let (low, high, text) = describe(now);
        let mut overlap = false;
        let mut clear = !prior.is_empty();
        let mut increased = !prior.is_empty();
        let mut earlier = Vec::new();
        let mut rates = Vec::new();
        for old in prior {
            let (left, right, detail) = describe(old);
            clear &= low > right;
            overlap |= low <= right && high >= left;
            increased &= u64::from(now.1) * u64::from(old.2) > u64::from(old.1) * u64::from(now.2);
            earlier.push(detail);
            rates.push(f64::from(old.1) / f64::from(old.2));
        }
        let note = if prior.is_empty() {
            "No earlier version."
        } else if clear {
            "Above every earlier interval."
        } else if increased {
            "Overlapping intervals leave the increase uncertain."
        } else {
            "No increase over every earlier share."
        };
        let sides = tool_reports::series(fact.value, rates);
        if overlap {
            out.overlapping_rates(ROW, &place, &sides);
        }
        out.completed_test(
            ROW,
            handler,
            BTreeMap::from([
                ("window_ms", window as usize),
                ("received", now.2 as usize),
                ("aside", now.1 as usize),
            ]),
        );
        out.explain(
            ROW,
            &place,
            format!(
                "{text} over {window} ms. Earlier observations [{}]. {note}",
                earlier.join(", ")
            ),
        );
        out.value(ROW, place, sides, Rests::OnPlace);
    }
    Ok(())
}
