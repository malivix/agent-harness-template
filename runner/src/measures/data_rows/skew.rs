//! Only paired records enter the denominator. Preserve gaps in both directions.
use super::{
    Answers, BTreeMap, MeasureId, NAME, Reason, Rests, Sides, View, previous, ratio, tool_reports,
};

pub(super) const ROW: MeasureId = MeasureId("training-serving-skew");
type History = (u32, u32, u32, u32, Vec<Option<[u32; 2]>>);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (different, paired, served, recomputed, old): History =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if old.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        if different > paired || old.iter().flatten().any(|[n, d]| *d == 0 || n > d) {
            return Err(Reason::ReportCut);
        }
        out.completed_test(
            ROW,
            name,
            BTreeMap::from([
                ("different", different as usize),
                ("paired", paired as usize),
                ("served_only", served as usize),
                ("recomputed_only", recomputed as usize),
            ]),
        );
        if paired == 0 || served != 0 || recomputed != 0 {
            out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
        }
        if old.iter().any(Option::is_none) {
            out.unresolved_item(ROW, place.gap(Reason::NoBaseReport));
        }
        if paired == 0 {
            continue;
        }
        out.explain(
            ROW,
            &place,
            format!(
                "{different} of {paired} paired values differed. \
                 {served} records were served only and {recomputed} recomputed only."
            ),
        );
        out.value(
            ROW,
            place,
            Sides {
                head: ratio([different, paired]),
                bases: previous(&old),
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
