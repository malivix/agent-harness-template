//! Join observations to the effective rule without executing project SQL.
use super::{Answers, BTreeMap, BaseMatch, Finding, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::ConcurrentRuns;
use crate::formats::declared_query;

pub(super) const ROW: MeasureId = MeasureId("business-rule-under-parallel");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    let mut expected = BTreeMap::new();
    for rule in &view.declared()?.rules {
        view.work()
            .draw((rule.name.len() + rule.store.len() + rule.query.len()) as u64 + 1)?;
        let name = format!("{} / {}", rule.store, rule.name);
        if !declared_query(&rule.query)
            || expected
                .insert(name, crate::sha256::hex(rule.query.as_bytes()))
                .is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    if expected.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let count = super::expected_bases(view);
    for fact in report.facts_of(ROW.0) {
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let data: ConcurrentRuns = serde_json::from_str(super::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        if expected.remove(name).as_ref() != Some(&data.query_hash) || data.prior.len() != count {
            return Err(Reason::UnclearLink);
        }
        if data.workers < 2
            || data.detected == 0
            || data.detected > data.rounds
            || data.violations > data.rounds
        {
            return Err(Reason::ReportCut);
        }
        out.completed_test(
            ROW,
            name,
            BTreeMap::from([
                ("workers", data.workers as usize),
                ("rounds", data.rounds),
                ("control_failures", data.detected),
                ("violations", data.violations),
            ]),
        );
        if data.violations > 0 {
            let mut finding = Finding::new(
                tool_reports::place_of(fact),
                format!(
                    "The rule failed in {} of {} rounds with {} concurrent callers.",
                    data.violations, data.rounds, data.workers
                ),
            );
            finding.at_base = data.prior.into_iter().map(BaseMatch::from).collect();
            out.finding(ROW, finding);
        }
    }
    if !expected.is_empty() {
        return Err(Reason::NotReported);
    }
    Ok(())
}
