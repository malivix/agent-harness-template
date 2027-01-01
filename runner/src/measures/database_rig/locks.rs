//! Potential cycles, test failures and production totals have different denominators.
use super::{Answers, BTreeMap, Finding, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::LockCounts;
pub(super) const ROW: MeasureId = MeasureId("db-lock-order-cycles");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    let mut totals = None;
    let mut findings = Vec::new();
    for fact in report.facts_of(ROW.0) {
        let text = super::payload(view, fact)?;
        match fact.unit.as_deref() {
            Some("counts") if totals.is_none() => {
                let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
                let counts: LockCounts =
                    serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
                totals = Some((name, counts));
            }
            None => findings.push(Finding::new(tool_reports::place_of(fact), text)),
            _ => return Err(Reason::UnknownForm),
        }
    }
    let (name, totals) = totals.ok_or(Reason::ReportCut)?;
    if totals.cycles.checked_add(totals.unretried) != Some(findings.len())
        || totals.transactions == 0
    {
        return Err(Reason::ReportCut);
    }
    let mut counts = BTreeMap::from([
        ("transactions", totals.transactions),
        ("deadlocks", totals.deadlocks),
        ("serialization", totals.serialization),
        ("cycles", totals.cycles),
        ("unretried", totals.unretried),
    ]);
    if let Some(rate) = totals.production {
        if rate.transactions == 0 || rate.deadlocks > rate.transactions {
            return Err(Reason::Undefined);
        }
        let ppm = u64::from(rate.deadlocks) * 1_000_000 / u64::from(rate.transactions);
        counts.insert("production_transactions", rate.transactions as usize);
        counts.insert("production_deadlocks", rate.deadlocks as usize);
        counts.insert(
            "production_deadlocks_per_million",
            usize::try_from(ppm).map_err(|_error| Reason::TooLarge)?,
        );
    }
    out.completed_test(ROW, name, counts);
    for finding in findings {
        out.finding(ROW, finding);
    }
    Ok(())
}
