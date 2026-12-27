//! The adapter `test_reports`: which tests ran, how they ended and how long they took.
//!
//! It starts no test. It reads the reports that the steps of the project have written.

use super::tool_reports::{Fact, Form, Seen, answer};
use super::{Adapter, Evidence, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;

mod examples;
mod inputs;
mod junit;

/// The adapter.
pub(super) const ADAPTER: TestReports = TestReports;

/// The adapter for reports of tests.
#[derive(Clone, Copy, Debug)]
pub(super) struct TestReports;

impl Adapter for TestReports {
    fn name(&self) -> &'static str {
        "test_reports"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(answer(request, |row, report| match (row, report.form) {
            (
                "broken-properties" | "generator-discard-share" | "generator-label-coverage",
                Form::Inputs,
            ) => inputs::read(row, &report.text),
            ("examples-that-run", Form::Text) => examples::read(&report.text),
            ("examples-that-run", Form::Junit) => junit::examples(&report.text),
            ("test-pass-gate", Form::Junit) => junit::failures(&report.text),
            ("test-time", Form::Junit) => junit::times(&report.text),
            ("requirement-test-links" | "threats-with-test", Form::Junit) => {
                junit::results(&report.text)
            }
            _ => Err(Reason::UnknownForm),
        }))
    }
}
