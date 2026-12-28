//! Ordered diagnostics for the blocked report. Only a failed gate writes this file.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::render::{Row, RowKind};
use crate::exit::HarnessError;
use crate::record::StepState;

pub(crate) const FILE: &str = "failures.json";

/// One final FAIL, UNKNOWN or MISSING row. A synthetic row can have no step record.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Failure {
    pub step: String,
    pub state: StepState,
    pub detail: String,
}

impl Failure {
    fn from_row(row: &Row) -> Option<Self> {
        let state = match row.kind {
            RowKind::Fail => StepState::Fail,
            RowKind::Unknown | RowKind::Missing => StepState::Unknown,
            RowKind::Pass
            | RowKind::Defer
            | RowKind::Skip
            | RowKind::Report
            | RowKind::GateDiff => return None,
        };
        // A diagnostic includes its own fix. For a tool fault or timeout the first
        // detail is a generic fix. Keep the specific reason in that case.
        let detail = row
            .lines
            .iter()
            .skip(1)
            .find(|line| !line.starts_with("note: "))
            .filter(|line| !line.starts_with("fix: ") && !line.starts_with("log: "))
            .or_else(|| row.lines.first())
            .map_or("no finding", String::as_str);
        Some(Self {
            step: row.id.clone(),
            state,
            detail: crate::runner_name::rename(detail).into_owned(),
        })
    }

    /// The gate record is the completion marker. Save the final order before it.
    pub(crate) fn write_all(folder: &Path, rows: &[Row]) -> Result<(), HarnessError> {
        let failures: Vec<Self> = rows.iter().filter_map(Self::from_row).collect();
        if failures.is_empty() {
            return Ok(());
        }
        let path = folder.join(FILE);
        let write = || -> std::io::Result<()> {
            let data = serde_json::to_vec_pretty(&failures)?;
            std::fs::write(&path, data)
        };
        write().map_err(|error| HarnessError::Environment {
            what: format!("cannot write {}: {error}", path.display()),
            install: "check that the checkout folder is writable".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn only_final_failures_in_gate_order_reach_the_report() {
        let fixture = Fixture::new("ordered_gate_failures");
        let row = |id: &str, kind, lines: &[&str]| Row {
            report_findings: None,
            did_not_finish: false,
            id: id.to_owned(),
            kind,
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            shown: crate::verify::render::Shown::default(),
        };
        let report = row("other", RowKind::Report, &["a report"]);
        Failure::write_all(fixture.root(), std::slice::from_ref(&report)).unwrap();
        let path = fixture.root().join(FILE);
        assert!(!path.exists());
        let rows = [
            row(
                "zz",
                RowKind::Fail,
                &["timeout", "fix: read the log", "FAIL      other: simulated"],
            ),
            report,
            row("aa", RowKind::Unknown, &["no inputs"]),
            row(
                "build",
                RowKind::Fail,
                &["1 failing findings", "note: tools", "main:4: invalid"],
            ),
        ];
        Failure::write_all(fixture.root(), &rows).unwrap();
        let saved: Vec<Failure> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let details: Vec<_> = saved
            .iter()
            .map(|item| (item.step.as_str(), item.state, item.detail.as_str()))
            .collect();
        assert_eq!(
            details,
            [
                ("zz", StepState::Fail, "timeout"),
                ("aa", StepState::Unknown, "no inputs"),
                ("build", StepState::Fail, "main:4: invalid"),
            ]
        );
    }
}
