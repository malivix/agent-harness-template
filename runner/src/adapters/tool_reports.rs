//! The adapter `tool_reports`: findings of compilers, linters and formatters.
//!
//! It starts no tool. It reads the reports that the steps of the project have written.

use super::{Adapter, Evidence, Request, Room};
use crate::exit::HarnessError;

pub(super) mod licences;
mod report;
mod sarif;
mod type_coverage;
mod unused;

pub(super) use report::{Fact, Form, REPORT, Seen, answer, text_of};
pub(crate) use report::{base_of, can_read};

/// The adapter.
pub(super) const ADAPTER: ToolReports = ToolReports;

/// The adapter for reports of tools.
#[derive(Clone, Copy, Debug)]
pub(super) struct ToolReports;

impl Adapter for ToolReports {
    fn name(&self) -> &'static str {
        "tool_reports"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(answer(request, |row, report| match (row, report.form) {
            ("type-coverage", Form::Json) => type_coverage::read(&report.text),
            ("type-and-lint-findings", Form::Text) => unused::read(report.tool, &report.text),
            (_, Form::Sarif) => sarif::read(row, &report.text),
            _ => Err(crate::engine::answer::Reason::UnknownForm),
        }))
    }
}

#[cfg(test)]
mod tests;
