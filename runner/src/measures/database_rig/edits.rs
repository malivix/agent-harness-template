//! Do not count invalid or unreached edits as detections.
use super::{Answers, BTreeMap, Finding, MeasureId, NAME, Reason, View, tool_reports};

pub(super) const ROW: MeasureId = MeasureId("query-config-mutants");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(ROW.0) {
        let place = tool_reports::place_of(fact);
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let text = fact.text.as_deref().ok_or(Reason::ReportCut)?;
        view.work().draw(text.len() as u64)?;
        let [caught, survived, invalid, equivalent, unreached]: [usize; 5] =
            serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
        out.completed_test(
            ROW,
            name,
            BTreeMap::from([
                ("caught", caught),
                ("survived", survived),
                ("invalid", invalid),
                ("equivalent", equivalent),
                ("unreached", unreached),
            ]),
        );
        if caught == 0 && survived > 0 {
            out.finding(
                ROW,
                Finding::new(place, "no test in this run noticed a change to the query"),
            );
        } else if caught == 0 && (equivalent == 0 || invalid > 0 || unreached > 0) {
            out.unknown(ROW, place.gap(Reason::NoQueryEdit));
        }
    }
    Ok(())
}
