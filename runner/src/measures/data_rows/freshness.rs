//! Compare exact seconds before displaying ages in minutes.
use super::{
    Amount, Answers, BaseValue, MeasureId, NAME, Reason, Rests, Sides, Value, View, tool_reports,
};
use crate::measures::Crossing;
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("data-freshness");
type History = (Option<u64>, Vec<Option<u64>>, u32, bool, u32, u32);

fn age(seconds: u64) -> Result<Value, Reason> {
    let n = Amount::Count(seconds)
        .as_number()
        .ok_or(Reason::Undefined)?;
    Ok(Value::exact(Amount::Number(n / 60.0)))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (current, prior, limit, closed, rows, valid): History =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if prior.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        let counts = BTreeMap::from([
            ("rows", rows as usize),
            ("valid_times", valid as usize),
            ("closed", usize::from(closed)),
        ]);
        out.completed_test(ROW, name, counts);
        let Some(seconds) = current else {
            out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
            continue;
        };
        let late = seconds > u64::from(limit);
        let status = if closed {
            "The declared window was closed."
        } else if late {
            "The latest event was late."
        } else {
            "The event was within the limit."
        };
        out.explain(
            ROW,
            &place,
            format!("Age in minutes. Limit of {limit} seconds. {status}"),
        );
        out.declared_result(
            ROW,
            &place,
            if !closed && late {
                Crossing::Beyond
            } else {
                Crossing::Within
            },
        );
        let mut bases = Vec::new();
        for old in prior {
            bases.push(match old {
                Some(t) => BaseValue::same(age(t)?),
                None => BaseValue::Unknown(Reason::NotRecorded),
            });
        }
        out.value(
            ROW,
            place,
            Sides {
                head: age(seconds)?,
                bases,
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
