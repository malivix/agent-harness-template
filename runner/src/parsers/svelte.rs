//! Read the timestamped JSON diagnostics from `svelte-check --output machine-verbose`.
//! A pass requires one complete run. The summary counts files, errors and warnings.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::checks::{CheckOutput, ProgramOutput};
use crate::parsers::generic;

const QM: &str = "QM-05";

pub(super) fn parse(output: &ProgramOutput) -> CheckOutput {
    read(&output.stdout).unwrap_or_default()
}

fn record(line: &str) -> Option<&str> {
    let (stamp, payload) = line.split_once(' ')?;
    stamp.parse::<u64>().ok()?;
    Some(payload)
}

#[derive(Deserialize)]
struct Diagnostic {
    #[serde(rename = "type")]
    kind: String,
    #[serde(alias = "fn")]
    filename: String,
    start: Position,
    message: String,
}

#[derive(Deserialize)]
struct Position {
    line: u32,
}

fn read(bytes: &[u8]) -> Option<CheckOutput> {
    let mut lines = std::str::from_utf8(bytes).ok()?.lines();
    let folder = record(lines.next()?)?.strip_prefix("START ")?;
    folder.strip_prefix('"')?.strip_suffix('"')?;
    let last = record(lines.next_back()?)?;
    let mut report = CheckOutput::default();
    let mut warnings = 0_u64;
    let mut paths = BTreeSet::new();
    for line in lines {
        let row: Diagnostic = serde_json::from_str(record(line)?).ok()?;
        if row.filename.is_empty() || row.filename.contains(['\r', '\n']) {
            return None;
        }
        paths.insert(row.filename.clone());
        match row.kind.as_str() {
            "WARNING" => warnings = warnings.checked_add(1)?,
            "ERROR" => report.findings.push(generic::finding(
                QM,
                Some(row.filename.into()),
                Some(row.start.line.checked_add(1)?),
                row.message.lines().collect::<Vec<_>>().join(" "),
            )),
            _ => return None,
        }
    }
    let (files, errors, expected, affected) = totals(last)?;
    if errors > 0 && report.findings.is_empty() {
        report.findings.push(generic::finding(
            QM,
            None,
            None,
            format!("svelte-check reported {errors} errors"),
        ));
    }
    if warnings == expected
        && errors == u64::try_from(report.findings.len()).ok()?
        && affected == paths.len()
    {
        report.examined = files;
    }
    Some(report)
}

fn totals(last: &str) -> Option<(u64, u64, u64, usize)> {
    let fields = last.split_ascii_whitespace().take(10).collect::<Vec<_>>();
    let [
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
    Some((
        files.parse().ok()?,
        errors.parse().ok()?,
        warnings.parse().ok()?,
        affected.parse().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::sample;
    use std::path::Path;

    const START: &str = "1 START \".\"";
    const END: &str = "3 COMPLETED 15 FILES 0 ERRORS 0 WARNINGS 0 FILES_WITH_PROBLEMS";
    const WARNING: &str =
        r#"2 {"type":"WARNING","filename":"ok.svelte","start":{"line":1},"message":"Unused CSS"}"#;

    /// A byte-input target for the checker output. The corpus test replays it offline.
    fn fuzz_target(bytes: &[u8]) -> CheckOutput {
        let input = sample::output(0, bytes, b"");
        parse(&input)
    }

    #[test]
    fn svelte_needs_one_complete_report_with_inputs() {
        for invalid in [
            String::new(),
            END.to_owned(),
            format!("{START}\n2 COMPLETED 15 FILES"),
            format!("{START}\n{}", END.replace("15 FILES", "0 FILES")),
            format!("{START}\n{END}\n{END}"),
            format!("{START}\n{START}\n{END}"),
            format!("{START}\n{END}\n3 START \".\""),
            format!("{START}\n2 FAILURE \"Lost connection\"\n{END}"),
            format!("{START}\n2 {{\n{END}"),
            format!("{START}\n{WARNING}\n{END}"),
        ] {
            assert_eq!(fuzz_target(invalid.as_bytes()).examined, 0, "{invalid}");
        }
        let valid = fuzz_target(format!("{START}\r\n{END}\r\n").as_bytes());
        assert_eq!(valid.examined, 15);
        assert_eq!(valid.findings.len(), 0);
        let failed = format!("{START}\n{}", END.replace("0 ERRORS", "1 ERRORS"));
        assert_eq!(fuzz_target(failed.as_bytes()).findings.len(), 1);
    }

    #[test]
    fn svelte_rejects_conflicting_diagnostic_fields_and_file_counts() {
        let summary = "3 COMPLETED 15 FILES 0 ERRORS 1 WARNINGS 1 FILES_WITH_PROBLEMS";
        let duplicate = WARNING.replacen('{', r#"{"type":"ERROR","#, 1);
        for (row, end) in [
            (duplicate, summary.to_owned()),
            (
                WARNING.to_owned(),
                summary.replace("1 FILES_WITH", "0 FILES_WITH"),
            ),
            (WARNING.replace("ok.svelte", ""), summary.to_owned()),
        ] {
            let log = format!("{START}\n{row}\n{end}");
            assert_eq!(fuzz_target(log.as_bytes()).examined, 0, "{log}");
        }
    }

    #[test]
    fn svelte_replay_and_mutations() {
        let log = format!(
            "{START}\n{WARNING}\n3 COMPLETED 15 FILES 0 ERRORS 1 WARNINGS 1 FILES_WITH_PROBLEMS"
        );
        let mut bytes = log.into_bytes();
        let valid = fuzz_target(&bytes);
        assert_eq!(valid.examined, 15);
        assert_eq!(valid.findings.len(), 0);
        for at in 0..bytes.len() {
            assert_eq!(fuzz_target(&bytes[..at]).examined, 0);
            let saved = std::mem::replace(&mut bytes[at], 0xff);
            assert_eq!(fuzz_target(&bytes).examined, 0);
            bytes[at] = saved;
        }
    }

    #[test]
    fn svelte_error_overrides_a_zero_exit_and_a_green_summary() {
        let bad = WARNING
            .replace("WARNING", "ERROR")
            .replace("ok.", r#"a\"b."#);
        let log = format!("{START}\n{bad}\n{END}");
        let result = fuzz_target(log.as_bytes());
        assert_eq!(result.findings.len(), 1);
        let finding = &result.findings[0];
        assert_eq!(finding.line, Some(2));
        assert_eq!(finding.path.as_deref(), Some(Path::new("a\"b.svelte")));
    }
}
