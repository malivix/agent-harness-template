//! Only paired records enter the denominator. Preserve gaps in both directions.
use super::{
    Answers, BTreeMap, MeasureId, NAME, Reason, Rests, Sides, View, previous, ratio, tool_reports,
};

pub(super) const ROW: MeasureId = MeasureId("training-serving-skew");
type Counts = [u32; 4];

fn record(out: &mut Answers<'_>, name: &str, [different, paired, served, recomputed]: Counts) {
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
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, ROW, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let counts: Vec<Counts> = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        let (current, bases) = counts.split_first().ok_or(Reason::ReportCut)?;
        if bases.len() != tool_reports::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        if counts.iter().any(|[n, d, _, _]| n > d) {
            return Err(Reason::ReportCut);
        }
        record(out, name, *current);
        let [different, paired, served, recomputed] = *current;
        let mut old = Vec::new();
        for (index, &base) in bases.iter().enumerate() {
            record(out, &format!("{name} / base {}", index + 1), base);
            old.push(match base {
                [n, d, 0, 0] if d > 0 => Some([n, d]),
                _ => None,
            });
        }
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
