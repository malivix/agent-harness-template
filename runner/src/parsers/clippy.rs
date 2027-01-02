//! The `clippy` step parser, for `cargo clippy --message-format json`. A warning-level
//! diagnostic is a finding too, so the step gates without `-D warnings`.
//!
//! cargo writes one JSON record per line to stdout ([cargo's JSON messages]). `examined` is the
//! count of `compiler-artifact` records. A stream with a line that is not JSON, or with no
//! `build-finished` record, did not end as cargo ends it, so it gives `examined = 0`.
//!
//! Each `compiler-message` at level `error` or `warning` is a finding. The lint name picks the
//! QM row: the size lints have their own rows, the four checked-arithmetic lints count against
//! QM-109, and every other record counts against QM-05. A lint reported by two targets of one
//! crate prints once.
//!
//! [cargo's JSON messages]: https://doc.rust-lang.org/cargo/reference/external-tools.html#json-messages

use serde_json::Value;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::{exit_finding, relative};
use crate::record::Finding;

/// The measure of a record whose lint has no own row.
const QM_WARNINGS: &str = "QM-05";

/// The fix line of a record whose lint gives no help text.
const FIX: &str = "fix the code; an #[expect] needs a reason";

/// The lints with their own QM row.
const LINT_ROWS: &[(&str, &str)] = &[
    ("clippy::too_many_lines", "QM-10"),
    ("clippy::too_many_arguments", "QM-11"),
    ("clippy::fn_params_excessive_bools", "QM-11"),
    ("clippy::struct_excessive_bools", "QM-11"),
    ("clippy::excessive_nesting", "QM-12"),
    ("clippy::type_complexity", "QM-13"),
    ("clippy::indexing_slicing", "QM-109"),
    ("clippy::arithmetic_side_effects", "QM-109"),
    ("clippy::as_conversions", "QM-109"),
    ("clippy::string_slice", "QM-109"),
];

/// The help lines every denied lint carries, which are not the lint's own advice.
const BOILERPLATE: &[&str] = &["for further information visit", "to override `-D warnings`"];

/// Reads the JSON stream of `cargo clippy --message-format json`.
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
    let mut finished = false;
    let mut findings: Vec<Finding> = Vec::new();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            return Ok(unreadable(output));
        };
        match record.get("reason").and_then(Value::as_str) {
            Some("compiler-artifact") => examined = examined.saturating_add(1),
            Some("build-finished") => finished = true,
            Some("compiler-message") => {
                let found = record
                    .get("message")
                    .and_then(|message| finding(context, message));
                if let Some(found) = found.filter(|found| !findings.contains(found)) {
                    findings.push(found);
                }
            }
            Some(_) | None => {}
        }
    }
    if !finished {
        return Ok(unreadable(output));
    }
    findings.extend(exit_finding(output, &findings, QM_WARNINGS, FIX));
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// The record of a stream that did not parse: nothing examined, and the first error line
/// when the run failed.
fn unreadable(output: &ProgramOutput) -> CheckOutput {
    CheckOutput {
        examined: 0,
        findings: exit_finding(output, &[], QM_WARNINGS, FIX)
            .into_iter()
            .collect(),
        ..CheckOutput::default()
    }
}

/// The finding of one diagnostic, or `None` for a note, a help or a summary such as
/// `aborting due to 2 previous errors`.
fn finding(context: &ParseContext<'_>, message: &Value) -> Option<Finding> {
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let level = text(message, "level")?;
    let words = text(message, "message")?;
    let spans = message.get("spans").and_then(Value::as_array);
    let primary = spans.and_then(|spans| {
        spans
            .iter()
            .find(|span| span.get("is_primary").and_then(Value::as_bool) == Some(true))
    });
    if !matches!(level.as_str(), "error" | "warning") || (primary.is_none() && is_summary(&words)) {
        return None;
    }
    let code = message.get("code").and_then(|code| text(code, "code"));
    let qm = code
        .as_deref()
        .and_then(|code| LINT_ROWS.iter().find(|(lint, _)| *lint == code))
        .map_or(QM_WARNINGS, |(_, qm)| qm);
    Some(Finding {
        promoted_warning: promoted_warning(message),
        test_id: None,
        columns: primary.and_then(|span| {
            super::columns(
                span,
                ["line_start", "line_end", "column_start", "column_end"],
            )
        }),
        qm: qm.to_owned(),
        path: primary
            .and_then(|span| text(span, "file_name"))
            .map(|path| relative(context.root, &path)),
        line: primary
            .and_then(|span| span.get("line_start"))
            .and_then(Value::as_u64)
            .and_then(|line| u32::try_from(line).ok()),
        value: None,
        limit: None,
        message: match code {
            Some(code) => format!("{code}: {words}"),
            None => words,
        },
        fix: help(message).unwrap_or_else(|| FIX.to_owned()),
    })
}

/// Only a compiler note explains why this warning became an error.
fn promoted_warning(message: &Value) -> bool {
    message.get("level").and_then(Value::as_str) == Some("error")
        && message
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|children| {
                children.iter().any(|child| {
                    child.get("level").and_then(Value::as_str) == Some("note")
                        && child
                            .get("message")
                            .and_then(Value::as_str)
                            .is_some_and(|words| words.ends_with("implied by `-D warnings`"))
                })
            })
}

/// True for the closing lines rustc prints after the diagnostics.
fn is_summary(words: &str) -> bool {
    words.starts_with("aborting due to") || words.ends_with("emitted")
}

/// The lint's own help text: the first help child that is not boilerplate. A help such as
/// `try` that quotes no code gets its first suggested replacement.
fn help(message: &Value) -> Option<String> {
    let child = message
        .get("children")
        .and_then(Value::as_array)?
        .iter()
        .filter(|child| child.get("level").and_then(Value::as_str) == Some("help"))
        .find(|child| {
            child
                .get("message")
                .and_then(Value::as_str)
                .is_some_and(|words| !BOILERPLATE.iter().any(|start| words.starts_with(start)))
        })?;
    let words = child.get("message").and_then(Value::as_str)?;
    let replacement = child
        .get("spans")
        .and_then(Value::as_array)
        .and_then(|spans| spans.first())
        .and_then(|span| span.get("suggested_replacement"))
        .and_then(Value::as_str)
        .filter(|code| !code.is_empty() && !code.contains('\n'));
    Some(match replacement {
        Some(code) if !words.contains('`') => format!("{words} `{code}`"),
        Some(_) | None => words.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::parsers::sample::{context, cut, output};

    const CLEAN: &[u8] = include_bytes!("../../tests/data/parsers/clippy-clean.json");
    const FAILING: &[u8] = include_bytes!("../../tests/data/parsers/clippy-failing.json");
    const LOCKED: &[u8] = include_bytes!("../../tests/data/parsers/clippy-locked-error.txt");

    fn parsed(status: i32, stdout: &[u8], stderr: &[u8]) -> crate::checks::CheckOutput {
        let root = Path::new("/work/fixture");
        parse(&output(status, stdout, stderr), &context(root)).unwrap()
    }

    #[test]
    fn clippy_clean_sample_passes() {
        let parsed = parsed(0, CLEAN, b"");
        assert_eq!(parsed.findings, []);
        assert_eq!(parsed.examined, 2);
    }

    #[test]
    fn clippy_failing_sample_has_findings() {
        let parsed = parsed(101, FAILING, b"");
        // The lib and lib-test targets report the same two lints; each prints once.
        assert_eq!(parsed.findings.len(), 2);
        let lint = &parsed.findings[0];
        assert_eq!(lint.qm, "QM-05");
        assert_eq!(lint.path, Some(PathBuf::from("src/lib.rs")));
        assert_eq!(lint.line, Some(5));
        let problem = crate::verify::render::problem_of("lint", lint);
        assert_eq!(problem.place.unwrap().columns, Some((5, 16)));
        assert_eq!(problem.fact, "unneeded `return` statement");
        assert!(
            problem
                .notes
                .iter()
                .any(|note| note.contains("a warning blocks in this check"))
        );
        assert!(
            problem
                .notes
                .iter()
                .any(|note| note.contains("clippy::needless_return"))
        );
        assert_eq!(lint.fix, "remove `return`");
        let size = &parsed.findings[1];
        assert_eq!(size.qm, "QM-11");
        assert_eq!(size.line, Some(9));
        assert_eq!(size.fix, "fix the code; an #[expect] needs a reason");
    }

    #[test]
    fn a_lint_without_the_compiler_note_does_not_claim_warning_promotion() {
        let simple =
            String::from_utf8_lossy(FAILING).replace("implied by `-D warnings`", "set here");
        let parsed = parsed(101, simple.as_bytes(), b"");
        let other = crate::verify::render::problem_of("lint", &parsed.findings[0]);
        assert!(
            !other
                .notes
                .iter()
                .any(|note| note.contains("a warning blocks in this check"))
        );
    }

    #[test]
    fn clippy_empty_output_is_unknown() {
        let parsed = parsed(0, b"", b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn clippy_malformed_output_is_unknown() {
        let parsed = parsed(0, &cut(CLEAN), b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn clippy_nonzero_exit_without_findings_fails() {
        let parsed = parsed(101, b"", LOCKED);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error: cannot create the lock file /work/fixture/Cargo.lock because --locked was \
             passed to prevent this"
        );
    }
}
