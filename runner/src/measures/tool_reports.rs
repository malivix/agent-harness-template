//! The unit `tool_reports`. Its rows stand in `measures/tool_reports.toml`.

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

mod joined;

pub(super) use joined::{evidence, findings, for_grouping, gap, place_of, shares, whole_number};

/// The unit.
pub(super) const UNIT: ToolReports = ToolReports;

const NAME: &str = "tool_reports";

/// Speaks for the reports of compilers, linters and formatters.
#[derive(Debug)]
pub(super) struct ToolReports;

impl Unit for ToolReports {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [
            "type-and-lint-findings",
            "formatter-differences",
            "lock-across-wait",
            "useless-operations",
            "match-exhaustiveness",
        ] {
            findings(view, answers, MeasureId(row), NAME);
        }
        shares(view, answers, MeasureId("type-coverage"), NAME, "known");
        Ok(())
    }
}

/// Only facts about items an adapter finished can corroborate a source finding.
pub(super) fn completed<'a>(
    view: &View<'a>,
    adapter: &str,
    row: &'static str,
) -> Result<Vec<&'a crate::adapters::EvidenceFact>, Reason> {
    let Some(report) = view.optional_evidence(adapter)? else {
        return Ok(Vec::new());
    };
    let Some(done) = report.done.get(row) else {
        return Ok(Vec::new());
    };
    view.work().draw((done.len() + report.facts.len()) as u64)?;
    let done: std::collections::HashSet<_> = done.iter().collect();
    Ok(report
        .facts_of(row)
        .filter(|fact| done.contains(&fact.item))
        .collect())
}

#[cfg(test)]
mod tests;
