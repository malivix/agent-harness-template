//! An observed anomaly applies to one completed history.
use super::{Answers, BTreeMap, BaseMatch, Finding, MeasureId, NAME, Reason, View, tool_reports};

pub(super) const ROW: MeasureId = MeasureId("isolation-anomalies");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(ROW.0) {
        let (transactions, prior): (usize, Vec<bool>) =
            serde_json::from_str(super::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if prior.len() != super::expected_bases(view) {
            return Err(Reason::NoBaseReport);
        }
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        out.completed_test(ROW, name, BTreeMap::from([("transactions", transactions)]));
        let note = match fact.unit.as_deref() {
            Some("G0") => "The final lists require contradictory write orders (G0).",
            Some("G1c") => "Committed reads and writes form a dependency cycle (G1c).",
            Some("G2") => "No serial order explains which appends the readers missed (G2).",
            Some("none") => continue,
            _ => return Err(Reason::UnknownForm),
        };
        let class = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
        let place = tool_reports::place_of(fact).named(&format!("{name} {class}"));
        let mut finding = Finding::new(place, note);
        finding.at_base = prior.into_iter().map(BaseMatch::from).collect();
        out.finding(ROW, finding);
    }
    Ok(())
}
