//! The `deps-policy` step parser, for `cargo-deny --format json --log-level info check
//! licenses bans sources`.
//!
//! With `--format json`, cargo-deny writes each log line and each diagnostic as one JSON
//! object per line, on stderr. Each object has a `type` of `log`, `diagnostic` or `summary`,
//! and its body under `fields`. The `summary` object comes last and holds the error counts per
//! check. A run with no `summary` object was cut or stopped early, so it gives
//! `examined = 0`.
//!
//! `examined` is the crate count of the `gathered <N> crates` info log. The cargo-deny docs
//! describe no JSON field with that count, so it rests on the log text, read from 0.20.2
//! output. The pin is 0.21.0, whose text is unverified until the owner installs it. A run
//! with no such line gives `examined = 0` too.
//!
//! Each diagnostic with `severity` `error` is a finding. Its labels carry a line but no file,
//! and the line belongs to a different file per diagnostic. So a crate finding points at
//! `Cargo.lock`, where the crate sits, and a finding with no crate points at `deny.toml`.
//! A run that exits non-zero with no error diagnostic gets one finding per `ERROR` log line.
//! With none of those, each check whose `summary` error count is above 0 gives a finding,
//! and then the first plain `error` line of the output does.

use std::path::PathBuf;

use serde_json::Value;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::exit_finding;
use crate::record::Finding;

/// The measure of a policy finding.
const QM: &str = "QM-61";

/// The tail of the fix line of a policy finding. The cargo-deny message comes first.
const FIX_TAIL: &str = "remove the crate, or ask the owner to change deny.toml";

/// The fix of a crate with no licence, which is most often the project's own.
const FIX_UNLICENSED: &str = "in your own crate, set `publish = false` or `license` in Cargo.toml; \
                              for another crate, ask the owner";

/// The fix line of a run that stopped on a tool or config fault.
const FIX_RUN: &str = "fix the fault cargo-deny names, then run the step again";

/// Reads the JSON lines of a cargo-deny check run.
///
/// # Errors
///
/// Never; output that does not parse gives `examined = 0`.
#[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
pub fn parse(
    output: &ProgramOutput,
    _context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let mut summary = None;
    let mut gathered = None;
    let mut findings = Vec::new();
    let mut errors = Vec::new();
    for stream in [&output.stderr, &output.stdout] {
        for line in String::from_utf8_lossy(stream).lines() {
            let Ok(object) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let fields = &object["fields"];
            match object["type"].as_str() {
                Some("summary") => summary = Some(fields.clone()),
                Some("log") => {
                    gathered = gathered.or_else(|| crate_count(fields));
                    errors.extend(error_log(fields));
                }
                Some("diagnostic") => findings.extend(diagnostic(fields)),
                Some(_) | None => {}
            }
        }
    }
    if findings.is_empty() && output.status.is_some_and(|code| code != 0) {
        findings = errors;
    }
    if findings.is_empty() {
        findings.extend(summary.iter().flat_map(counted_errors));
    }
    findings.extend(exit_finding(output, &findings, QM, FIX_RUN));
    let examined = if summary.is_some() {
        gathered.unwrap_or(0)
    } else {
        0
    };
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// One finding per check whose `summary` error count is above 0. It covers a run whose error
/// diagnostics this parser could not read, so a changed diagnostic shape never passes.
fn counted_errors(fields: &Value) -> Vec<Finding> {
    let Some(checks) = fields.as_object() else {
        return Vec::new();
    };
    checks
        .iter()
        .filter_map(|(check, counts)| {
            let count = counts["errors"].as_u64().filter(|count| *count > 0)?;
            let noun = if count == 1 { "error" } else { "errors" };
            Some(Finding {
                promoted_warning: false,
                test_id: None,
                columns: None,
                qm: QM.to_owned(),
                path: None,
                line: None,
                value: None,
                limit: None,
                message: format!(
                    "cargo-deny counted {count} {check} {noun} with no error diagnostic"
                ),
                fix: FIX_RUN.to_owned(),
            })
        })
        .collect()
}

/// The `N` of a `gathered N crates in ...` info log.
fn crate_count(fields: &Value) -> Option<u64> {
    let message = fields["message"].as_str()?;
    let rest = message.strip_prefix("gathered ")?;
    let (count, tail) = rest.split_once(' ')?;
    if !tail.starts_with("crates") {
        return None;
    }
    count.parse().ok()
}

/// The finding of an `ERROR` log line: the first line of its message.
fn error_log(fields: &Value) -> Option<Finding> {
    if fields["level"].as_str() != Some("ERROR") {
        return None;
    }
    let message = fields["message"].as_str()?.lines().next()?.trim();
    Some(Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: None,
        line: None,
        value: None,
        limit: None,
        message: message.to_owned(),
        fix: FIX_RUN.to_owned(),
    })
}

/// The finding of a diagnostic with `severity` `error`, or `None` for a note, help or
/// warning.
fn diagnostic(fields: &Value) -> Option<Finding> {
    if fields["severity"].as_str() != Some("error") {
        return None;
    }
    let message = fields["message"].as_str().unwrap_or("cargo-deny error");
    let code = fields["code"].as_str().unwrap_or("error");
    let krate = fields["graphs"]
        .as_array()
        .and_then(|graphs| graphs.first())
        .map(|graph| &graph["Krate"]);
    let krate = krate.and_then(|krate| {
        Some(format!(
            "{} {}",
            krate["name"].as_str()?,
            krate["version"].as_str()?
        ))
    });
    let labels = fields["labels"].as_array().map_or(&[][..], Vec::as_slice);
    let detail = labels
        .iter()
        .rev()
        .find_map(|label| {
            let span = label["span"].as_str()?;
            let note = label["message"].as_str().unwrap_or_default();
            Some(if note.is_empty() {
                format!("`{span}`")
            } else {
                format!("{note}: `{span}`")
            })
        })
        .unwrap_or_default();
    let (path, line, text) = match &krate {
        Some(krate) => (
            "Cargo.lock",
            None,
            format!("crate `{krate}`: {message} ({code}; {detail})"),
        ),
        None => (
            "deny.toml",
            labels
                .first()
                .and_then(|label| label["line"].as_u64())
                .and_then(|line| u32::try_from(line).ok()),
            format!("{message} ({code}; {detail})"),
        ),
    };
    Some(Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: Some(PathBuf::from(path)),
        line,
        value: None,
        limit: None,
        message: text,
        fix: if code == "unlicensed" {
            FIX_UNLICENSED.to_owned()
        } else {
            format!("{message}; {FIX_TAIL}")
        },
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::parsers::sample::{context, cut, output};

    const CLEAN: &[u8] = include_bytes!("../../tests/data/deny/clean.jsonl");
    const BANNED: &[u8] = include_bytes!("../../tests/data/deny/banned-licence.jsonl");
    const NO_LOCKFILE: &[u8] = include_bytes!("../../tests/data/deny/no-lockfile.jsonl");

    fn parsed(status: i32, stdout: &[u8], stderr: &[u8]) -> CheckOutput {
        let root = Path::new("/work/fixture");
        parse(&output(status, stdout, stderr), &context(root)).unwrap()
    }

    #[test]
    fn deps_policy_clean_sample_passes() {
        let parsed = parsed(0, b"", CLEAN);
        assert_eq!(parsed.findings, []);
        assert_eq!(parsed.examined, 60);
    }

    #[test]
    fn deps_policy_failing_sample_has_findings() {
        let parsed = parsed(4, b"", BANNED);
        assert_eq!(parsed.examined, 1);
        let finding = parsed.findings.first().unwrap();
        assert_eq!(finding.qm, "QM-61");
        assert_eq!(finding.path, Some(PathBuf::from("Cargo.lock")));
        assert!(finding.fix.ends_with(FIX_TAIL), "{}", finding.fix);
    }

    /// Each new Rust project met "remove the crate" about its own crate.
    #[test]
    fn a_crate_without_a_licence_gets_a_help_that_fits() {
        let line = br#"{"type":"diagnostic","fields":{"severity":"error","code":"unlicensed","message":"demo = 0.1.0 is unlicensed","graphs":[{"Krate":{"name":"demo","version":"0.1.0"}}],"labels":[]}}"#;
        let parsed = parsed(4, b"", line);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(parsed.findings[0].fix, FIX_UNLICENSED);
    }

    #[test]
    fn planted_deps_policy_banned_licence() {
        let parsed = parsed(4, b"", BANNED);
        assert_eq!(parsed.findings.len(), 1, "{:?}", parsed.findings);
        let finding = &parsed.findings[0];
        assert_eq!(
            finding.fix,
            "failed to satisfy license requirements; remove the crate, or ask the owner to \
             change deny.toml"
        );
        assert!(
            finding.message.contains("`licence-fault 0.1.0`"),
            "{}",
            finding.message
        );
        assert!(
            finding.message.contains("GPL-3.0-only"),
            "{}",
            finding.message
        );
    }

    #[test]
    fn deps_policy_empty_output_is_unknown() {
        let parsed = parsed(0, b"", b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn deps_policy_malformed_output_is_unknown() {
        let parsed = parsed(0, b"", &cut(CLEAN));
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn deps_policy_nonzero_exit_without_findings_fails() {
        let parsed = parsed(
            101,
            b"",
            b"error: failed to parse manifest at `Cargo.toml`\n\nCaused by:\n  bad key\n",
        );
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error: failed to parse manifest at `Cargo.toml`"
        );
    }

    #[test]
    fn deps_policy_summary_errors_without_diagnostic_fail() {
        let text = String::from_utf8_lossy(BANNED);
        let kept: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("gathered ") || line.contains("\"summary\""))
            .collect();
        let kept = kept.join("\n");
        let parsed = parsed(4, b"", kept.as_bytes());
        assert_eq!(parsed.examined, 1);
        assert_eq!(parsed.findings.len(), 1, "{:?}", parsed.findings);
        assert_eq!(
            parsed.findings[0].message,
            "cargo-deny counted 1 licenses error with no error diagnostic"
        );
        assert_eq!(parsed.findings[0].fix, FIX_RUN);
    }

    #[test]
    fn deps_policy_error_log_is_a_finding() {
        let parsed = parsed(1, b"", NO_LOCKFILE);
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings.len(), 2, "{:?}", parsed.findings);
        assert!(
            parsed.findings[0]
                .message
                .starts_with("failed to fetch crates: error: cannot create the lock file"),
            "{}",
            parsed.findings[0].message
        );
        assert_eq!(parsed.findings[0].fix, FIX_RUN);
    }
}
