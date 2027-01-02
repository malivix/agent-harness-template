//! The `doctest` step parser, for `cargo test --doc`.
//!
//! libtest's JSON format needs a nightly flag, so this parser reads libtest's text output on
//! stdout. Each package prints one block: `running N tests`, one `test <name> ... <result>`
//! line per test, then `test result:`. `examined` is the count of blocks in which at least one
//! test passed or failed. A package with no doc test, or with only `ignore` examples, does not
//! count (plan index decision log); when every block is whole and none ran a test, the step is
//! skipped, since a library may have no doc example. Where the change since the merge base took
//! the last doc example out of the files it touches, the output gives `examined = 0` and says
//! so. A block
//! with no whole `test result:` line, or whose counts do not add up to its `N`, was cut, so
//! the output gives `examined = 0`.

use std::path::PathBuf;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::{evidence, exit_finding, relative};
use crate::record::Finding;

mod doc_examples;

/// The measure of a failing doc test.
const QM: &str = "QM-39";

/// The fix line of every `doctest` finding.
const FIX: &str = "fix the doc example";

/// Reads the output of `cargo test --doc`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run. Output that does not parse gives
/// `examined = 0`.
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut examined: u64 = 0;
    let mut blocks: u64 = 0;
    let mut open: Option<u64> = None;
    let mut findings: Vec<Finding> = Vec::new();
    for line in stdout.lines() {
        if let Some(count) = running(line) {
            if open.replace(count).is_some() {
                return Ok(unreadable(output));
            }
        } else if line.starts_with("test result:") {
            match (open.take(), result_count(line)) {
                (Some(count), Some((total, ran))) if count == total => {
                    blocks = blocks.saturating_add(1);
                    if ran > 0 {
                        examined = examined.saturating_add(1);
                    }
                }
                _ => return Ok(unreadable(output)),
            }
        } else if let Some(found) = failed(context, line) {
            findings.push(found);
        }
    }
    if open.is_some() {
        return Ok(unreadable(output));
    }
    if !findings.is_empty() {
        add_reasons(&mut findings, &evidence::read(output, context));
    }
    findings.extend(exit_finding(output, &findings, QM, FIX));
    let none_ran = examined == 0 && blocks > 0 && findings.is_empty();
    if none_ran
        && let Some(base) = context.merge_base
        && let Some(path) = doc_examples::taken_out(context.root, base)?
    {
        return Ok(taken_out(path));
    }
    Ok(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: none_ran.then(|| "the library has no doc example to run".to_owned()),
        note: None,
    })
}

/// Adds to each failed example what it printed about its failure.
fn add_reasons(findings: &mut [Finding], seen: &evidence::TestsSeen) {
    for finding in findings {
        let is_own = |test: &&evidence::FailedTest| {
            finding.message == format!("doc test {} failed", test.name)
        };
        let test = seen.failed.iter().find(is_own);
        if let Some(test) = test.filter(|test| !test.cause.reason.is_empty()) {
            finding.message = format!("{}: {}", finding.message, test.cause.reason);
        }
    }
}

/// The record of a run whose change took the doc examples out of `path`.
fn taken_out(path: PathBuf) -> CheckOutput {
    CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined: 0,
        findings: vec![Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: QM.to_owned(),
            path: Some(path),
            line: None,
            value: None,
            limit: None,
            message: "this change takes out the doc examples that the merge base ran".to_owned(),
            fix: "put a doc example back; to drop the check on purpose, remove the doctest step \
                  from harness/gates.toml, which the owner approves"
                .to_owned(),
        }],
        skipped: None,
        note: None,
    }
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

/// The test count of a `running N tests` line.
fn running(line: &str) -> Option<u64> {
    line.strip_prefix("running ")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The counts of a whole `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0
/// filtered out; finished in 0.00s` line: every test it names, then the tests that passed or
/// failed. `None` for a line that was cut.
fn result_count(line: &str) -> Option<(u64, u64)> {
    let (_, counts) = line.split_once(". ")?;
    let (counts, time) = counts.rsplit_once("; finished in ")?;
    if !time.ends_with('s') {
        return None;
    }
    let mut numbers = [0_u64; 4];
    let labels = ["passed", "failed", "ignored", "measured"];
    for ((part, label), slot) in counts.split("; ").zip(labels).zip(&mut numbers) {
        *slot = part.strip_suffix(label)?.trim().parse().ok()?;
    }
    let [passed, failed, ignored, measured] = numbers;
    let ran = passed.saturating_add(failed);
    Some((ran.saturating_add(ignored).saturating_add(measured), ran))
}

/// The finding of a `test <path> - <item> (line N) ... FAILED` line.
fn failed(context: &ParseContext<'_>, line: &str) -> Option<Finding> {
    let name = line.strip_prefix("test ")?.strip_suffix(" ... FAILED")?;
    let path = name.split_once(" - ").map_or(name, |(path, _)| path);
    let number = name
        .rsplit_once("(line ")
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .and_then(|number| number.parse().ok());
    Some(Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: Some(relative(context.root, path)),
        line: number,
        value: None,
        limit: None,
        message: format!("doc test {name} failed"),
        fix: FIX.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::parsers::sample::{context, cut, output};

    /// A change that takes the last doc example out does not turn the step off.
    #[test]
    fn planted_doc_examples_taken_out_are_not_a_skip() {
        let fixture = crate::fixture::Fixture::new("doctest_taken_out");
        fixture.git_init();
        fixture.write(
            "src/lib.rs",
            "/// ```\n/// assert!(true);\n/// ```\npub fn a() {}\n",
        );
        let base = fixture.commit("feat: add a");
        let parsed = |now: &str| {
            fixture.write("src/lib.rs", now);
            let mut context = context(fixture.root());
            context.merge_base = Some(&base);
            parse(&output(0, NO_TEST, b""), &context).unwrap()
        };
        for now in [
            "pub fn a() {}\n",
            "/// ```ignore\n/// x\n/// ```\npub fn a() {}\n",
        ] {
            let found = parsed(now);
            assert_eq!((found.examined, found.skipped), (0, None), "{now}");
            assert_eq!(found.findings.len(), 1, "{now}");
            assert_eq!(found.findings[0].path, Some(PathBuf::from("src/lib.rs")));
        }
        // An example is still there, such as in a program, whose examples cargo never runs.
        let kept = parsed("//! ```\n//! assert!(1 == 1);\n//! ```\npub fn a() {}\n");
        assert!(kept.skipped.is_some());
    }

    const CLEAN: &[u8] = include_bytes!("../../tests/data/parsers/doctest-clean.txt");
    const FAILING: &[u8] = include_bytes!("../../tests/data/parsers/doctest-failing.txt");
    const NO_TEST: &[u8] = include_bytes!("../../tests/data/parsers/doctest-no-test.txt");
    const IGNORED: &[u8] = include_bytes!("../../tests/data/parsers/doctest-ignored.txt");
    const COMPILE: &[u8] = include_bytes!("../../tests/data/parsers/doctest-compile-error.txt");

    fn parsed(status: i32, stdout: &[u8], stderr: &[u8]) -> crate::checks::CheckOutput {
        let root = Path::new("/work/fixture");
        parse(&output(status, stdout, stderr), &context(root)).unwrap()
    }

    #[test]
    fn doctest_clean_sample_passes() {
        let parsed = parsed(0, CLEAN, b"");
        assert_eq!(parsed.findings, []);
        assert_eq!(parsed.examined, 1);
    }

    #[test]
    fn doctest_failing_sample_has_findings() {
        let parsed = parsed(101, FAILING, b"");
        let finding = parsed.findings.first().unwrap();
        assert_eq!(finding.qm, "QM-39");
        assert_eq!(finding.path, Some(PathBuf::from("src/lib.rs")));
        assert_eq!(finding.line, Some(5));
        assert_eq!(finding.fix, "fix the doc example");
    }

    #[test]
    fn doctest_empty_output_is_unknown() {
        assert_eq!(parsed(0, b"", b"").examined, 0);
        // A package whose doc-test run held no test does not count.
        assert_eq!(parsed(0, NO_TEST, b"").examined, 0);
    }

    #[test]
    fn doctest_ignored_only_block_does_not_count() {
        let parsed = parsed(0, IGNORED, b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    /// A library with no doc example is healthy: whole blocks that ran no test skip the step.
    /// A run that failed, or whose output is cut or empty, never does.
    #[test]
    fn doctest_with_no_example_is_skipped() {
        for sample in [NO_TEST, IGNORED] {
            assert!(parsed(0, sample, b"").skipped.is_some());
            assert_eq!(parsed(0, &cut(sample), b"").skipped, None);
            let crashed = parsed(101, sample, b"error: boom");
            assert_eq!((crashed.skipped, crashed.findings.len()), (None, 1));
        }
        assert_eq!(parsed(0, b"", b"").skipped, None);
    }

    #[test]
    fn doctest_malformed_output_is_unknown() {
        let parsed = parsed(0, &cut(CLEAN), b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn doctest_nonzero_exit_without_findings_fails() {
        let parsed = parsed(101, b"", COMPILE);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error[E0425]: cannot find value `missing` in this scope"
        );
    }
}
