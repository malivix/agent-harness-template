//! Count files in the terminal report from `svelte-check --output machine`.
//! Warnings stay in the log. Errors fail QM-05 even with a zero exit.

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::config::gates::ParseSpec;
use crate::exit::HarnessError;
use crate::parsers::generic;

const QM: &str = "QM-05";
const ERROR: &str = r#"^\d+ ERROR "(?P<path>[^"]+)" (?P<line>\d+):\d+ "(?P<msg>.*)"$"#;

/// Read exactly one final summary. Missing or partial counts cannot prove a pass.
fn counts(text: &str) -> Option<(u64, u64)> {
    let mut lines = text.trim_end().lines();
    let last = lines.next_back()?;
    let mut started = false;
    for line in lines {
        match line.split_ascii_whitespace().nth(1) {
            Some("START") if !started => {
                let (stamp, folder) = line.split_once(" START ")?;
                stamp.parse::<u64>().ok()?;
                folder.strip_prefix('"')?.strip_suffix('"')?;
                started = true;
            }
            Some("START" | "COMPLETED") => return None,
            _ => {}
        }
    }
    started.then_some(())?;
    totals(last)
}

fn totals(last: &str) -> Option<(u64, u64)> {
    let fields = last.split_ascii_whitespace().take(11).collect::<Vec<_>>();
    let [
        stamp,
        "COMPLETED",
        files,
        "FILES",
        errors,
        "ERRORS",
        warnings,
        "WARNINGS",
        affected,
        "FILES_WITH_PROBLEMS",
    ] = fields.as_slice()
    else {
        return None;
    };
    stamp.parse::<u64>().ok()?;
    warnings.parse::<u64>().ok()?;
    affected.parse::<u64>().ok()?;
    Some((files.parse().ok()?, errors.parse().ok()?))
}

pub(super) fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let spec = ParseSpec {
        pattern: Some(ERROR.to_owned()),
        measure: Some(QM.to_owned()),
        ..ParseSpec::NONE
    };
    let mut report = generic::lines(
        output,
        &ParseContext {
            spec: &spec,
            ..*context
        },
    )?;
    let (files, errors) = counts(&String::from_utf8_lossy(&output.stdout)).unwrap_or_default();
    report.examined = files;
    if errors > 0 && report.findings.is_empty() {
        report.findings.push(generic::finding(
            QM,
            None,
            None,
            format!("svelte-check reported {errors} errors"),
        ));
    }
    Ok(report)
}
