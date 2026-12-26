//! The unit `tool_reports`. Its rows stand in `measures/tool_reports.toml`.

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

mod joined;

pub(super) use joined::{evidence, findings, gap, shares, whole_number};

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
            "useless-operations",
            "match-exhaustiveness",
        ] {
            findings(view, answers, MeasureId(row), NAME);
        }
        shares(view, answers, MeasureId("type-coverage"), NAME, "known");
        Ok(())
    }
}

#[cfg(test)]
mod tests;
