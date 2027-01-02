//! Compare each group's success rate with its own earlier intervals.
use super::{
    Amount, Answers, BTreeMap, BaseValue, MeasureId, NAME, Reason, Rests, Sides, Value, View,
    tool_reports,
};
use crate::measures::{Crossing, mutation::wilson};
pub(super) const ROW: MeasureId = MeasureId("worst-slice-gap");
type Counts = Option<[u64; 2]>;

fn interval([n, d]: [u64; 2]) -> Result<(f64, f64), Reason> {
    let small = |v| {
        u32::try_from(v)
            .map(f64::from)
            .map_err(|_error| Reason::TooLarge)
    };
    Ok(wilson(small(n)?, small(d)?))
}

fn comparison(now: [u64; 2], old: &[Counts]) -> Result<(Crossing, String), Reason> {
    let (low, high) = interval(now)?;
    let mut below = true;
    let mut complete = !old.is_empty();
    let mut previous = Vec::new();
    for pair in old {
        if let Some(counts) = pair {
            let (left, right) = interval(*counts)?;
            below &= high < left;
            previous.push(format!("[{left:.4}, {right:.4}]"));
        } else {
            complete = false;
            previous.push("unknown".to_owned());
        }
    }
    let (result, note) = if !complete {
        (Crossing::NotComparable, "Missing earlier counts.")
    } else if below {
        (Crossing::Beyond, "Below every earlier interval.")
    } else {
        (Crossing::Within, "No clear decline.")
    };
    let text = format!(
        "{} of {} successes. 95% Wilson interval [{low:.4}, {high:.4}]. Earlier intervals {}. {note}",
        now[0],
        now[1],
        previous.join(", ")
    );
    Ok((result, text))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let counts: Vec<Counts> = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        if counts.len() != tool_reports::expected_bases(view) + 1 {
            return Err(Reason::NoBaseReport);
        }
        if counts.iter().flatten().any(|[n, d]| *d == 0 || n > d) {
            return Err(Reason::UnknownForm);
        }
        let Some(now) = counts[0] else {
            out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
            continue;
        };
        let old = &counts[1..];
        let note = match fact.unit.as_deref() {
            Some("gap") => {
                out.informational_by_default(ROW, &place);
                "Largest difference between current group success rates.".to_owned()
            }
            Some("rate") => {
                let (result, text) = comparison(now, old)?;
                out.group_result(ROW, &place, result);
                let count = |v| usize::try_from(v).map_err(|_error| Reason::TooLarge);
                out.completed_test(
                    ROW,
                    name,
                    BTreeMap::from([("hits", count(now[0])?), ("trials", count(now[1])?)]),
                );
                text
            }
            _ => return Err(Reason::UnknownForm),
        };
        let rate = |[part, whole]: [u64; 2]| {
            let value = Amount::Share { part, whole }
                .as_number()
                .ok_or(Reason::UnknownForm)?;
            Ok(Value::exact(Amount::Number(value)))
        };
        let bases = old
            .iter()
            .map(|prior| match prior {
                Some(pair) => Ok(BaseValue::same(rate(*pair)?)),
                None => Ok(BaseValue::Unknown(Reason::NotRecorded)),
            })
            .collect::<Result<Vec<_>, Reason>>()?;
        out.explain(ROW, &place, note);
        out.value(
            ROW,
            place,
            Sides {
                head: rate(now)?,
                bases,
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
