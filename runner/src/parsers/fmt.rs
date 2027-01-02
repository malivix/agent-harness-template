//! The `fmt` step parser, for `cargo fmt --all --check -- -v`.
//!
//! In verbose mode, rustfmt 1.11.0 prints `Formatting <path>` for each file it reads. Each
//! rustfmt call, one per crate target, ends with a `Spent ... in the formatting phase` line.
//! `examined` is the count of `Formatting` lines, so a run that read no file is `UNKNOWN`. A
//! check finding prints as a `Diff in <path>:<line>:` record.
//!
//! A `Formatting` line with no whole `Spent` line after it was cut. A diff on a zero exit is not
//! what rustfmt prints. Both give `examined = 0`.

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::{exit_finding, relative};
use crate::record::Finding;

/// The measure of a format diff.
const QM: &str = "QM-01";

/// The fix line of every `fmt` finding.
const FIX: &str = "run cargo fmt --all";

/// Reads the output of `cargo fmt --all --check -- -v`.
///
/// # Errors
///
/// Never; output that does not parse gives `examined = 0`.
#[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut examined: u64 = 0;
    let mut open = false;
    let mut findings: Vec<Finding> = Vec::new();
    for line in stdout.lines() {
        if line.starts_with("Formatting ") {
            open = true;
            examined = examined.saturating_add(1);
        } else if line.starts_with("Spent ") && line.ends_with(" in the formatting phase") {
            open = false;
        } else if let Some(found) = diff_finding(context, line) {
            findings.push(found);
        }
    }
    if open || (output.status == Some(0) && !findings.is_empty()) {
        return Ok(unreadable(output));
    }
    findings.extend(exit_finding(output, &findings, QM, FIX));
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// The record of output that did not parse: nothing examined, and the first error line when
/// the run failed.
fn unreadable(output: &ProgramOutput) -> CheckOutput {
    CheckOutput {
        examined: 0,
        findings: exit_finding(output, &[], QM, FIX).into_iter().collect(),
        ..CheckOutput::default()
    }
}

/// The finding of one `Diff in <path>:<line>:` line, or `None` for any other line.
fn diff_finding(context: &ParseContext<'_>, line: &str) -> Option<Finding> {
    let place = line.strip_prefix("Diff in ")?.strip_suffix(':')?;
    let (path, number) = place.rsplit_once(':')?;
    Some(Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: Some(relative(context.root, path)),
        line: number.parse().ok(),
        value: None,
        limit: None,
        message: "rustfmt would change this code".to_owned(),
        fix: FIX.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::parsers::sample::{context, cut, output};

    const CLEAN: &[u8] = include_bytes!("../../tests/data/parsers/fmt-clean.txt");
    const FAILING: &[u8] = include_bytes!("../../tests/data/parsers/fmt-failing.txt");
    const PARSE_ERROR: &[u8] = include_bytes!("../../tests/data/parsers/fmt-parse-error.txt");

    fn parsed(status: i32, stdout: &[u8], stderr: &[u8]) -> crate::checks::CheckOutput {
        let root = Path::new("/work/fixture");
        parse(&output(status, stdout, stderr), &context(root)).unwrap()
    }

    #[test]
    fn fmt_clean_sample_passes() {
        // One rustfmt call reads both files of the crate, then prints one `Spent` line.
        let parsed = parsed(0, CLEAN, b"");
        assert_eq!(parsed.findings, []);
        assert_eq!(parsed.examined, 2);
    }

    #[test]
    fn fmt_failing_sample_has_findings() {
        let parsed = parsed(1, FAILING, b"");
        assert_eq!(parsed.examined, 1);
        let finding = parsed.findings.first().unwrap();
        assert_eq!(finding.qm, "QM-01");
        assert_eq!(finding.path, Some(PathBuf::from("src/lib.rs")));
        assert_eq!(finding.line, Some(5));
        assert_eq!(finding.fix, "run cargo fmt --all");
    }

    #[test]
    fn fmt_empty_output_is_unknown() {
        let parsed = parsed(0, b"", b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn fmt_malformed_output_is_unknown() {
        let parsed = parsed(0, &cut(CLEAN), b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn fmt_nonzero_exit_without_findings_fails() {
        let parsed = parsed(101, b"", PARSE_ERROR);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error: this file contains an unclosed delimiter"
        );
    }
}
