//! The unit `test_reports`. Its rows stand in `measures/test_reports.toml`.

use super::tool_reports::{evidence, findings, gap, shares, whole_number};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

mod generators;
mod links;
mod times;

/// The unit.
pub(super) const UNIT: TestReports = TestReports;

const NAME: &str = "test_reports";

/// Speaks for the reports of tests.
#[derive(Debug)]
pub(super) struct TestReports;

impl Unit for TestReports {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        findings(view, answers, MeasureId("test-pass-gate"), NAME);
        findings(view, answers, MeasureId("examples-that-run"), NAME);
        findings(view, answers, MeasureId("broken-properties"), NAME);
        let discards = MeasureId("generator-discard-share");
        shares(view, answers, discards, NAME, "discarded");
        generators::labels(view, answers);
        times::run(view, answers);
        links::requirements(view, answers);
        links::threats(view, answers);
        Ok(())
    }
}
