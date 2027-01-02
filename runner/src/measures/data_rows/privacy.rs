//! Keep each owner limit separate from the other two.
use super::{Answers, BTreeMap, MeasureId, NAME, Reason, View, tool_reports};
use crate::measures::Crossing;
pub(super) const ROW: MeasureId = MeasureId("k-anonymity");
type Payload = (u32, u32, String, f64, bool, Vec<f64>);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (rows, groups, metric, limit, beyond, old): Payload =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if old.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        let rule = match metric.as_str() {
            "k" => "Rows in the smallest group, minimum",
            "l" => "Fewest distinct categories in any group, minimum",
            "t" => "Largest total variation from the overall category distribution, maximum",
            _ => return Err(Reason::UnknownForm),
        };
        out.completed_test(
            ROW,
            name,
            BTreeMap::from([("rows", rows as usize), ("groups", groups as usize)]),
        );
        out.declared_result(
            ROW,
            &place,
            if beyond {
                Crossing::Beyond
            } else {
                Crossing::Within
            },
        );
        let status = if beyond {
            "Outside the owner limit."
        } else {
            "Within the owner limit."
        };
        out.explain(
            ROW,
            &place,
            format!("{rule} {limit}. {status} Covers only the declared columns."),
        );
        out.value(
            ROW,
            place,
            tool_reports::series(fact.value, old),
            super::Rests::OnPlace,
        );
    }
    Ok(())
}
