//! The `test-output` parser, for a test command whose runner the harness does not know, such
//! as `npm test`. It is `exit-code` that also reads how many tests ran.
//!
//! `examined` is the sum of the passed and failed tests in every summary of `node --test` (its
//! own form and TAP), vitest, jest and mocha. A run whose summaries count none, because each
//! test is gone or skipped, examined nothing. `node --test` reports a file that holds no test
//! as one passed test with the name of the file, which does not count. When no summary is
//! known, the run is the one item, and the row says that the count is unknown.
//! A failed test in a known summary is a finding even if the command exits with zero.

use std::sync::LazyLock;

use regex::Regex;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::generic;
use crate::record::Finding;

/// The note of a run with no summary the parser knows.
const UNCOUNTED: &str = "the output holds no test count the harness knows (node --test, vitest, \
                         jest, mocha), so this pass only says that the command succeeded";

#[expect(
    clippy::unwrap_used,
    reason = "the patterns are literals that a test compiles"
)]
fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap()
}

/// A terminal colour sequence.
static COLOUR: LazyLock<Regex> = LazyLock::new(|| pattern("\u{1b}\\[[0-9;]*[A-Za-z]"));

/// `text` without the colours of a terminal.
pub(super) fn without_colour(text: &str) -> std::borrow::Cow<'_, str> {
    COLOUR.replace_all(text, "")
}

/// A `node --test` total.
static NODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:ℹ|#) (?:pass|fail) (\d+)$"));
/// A `node --test` pass of a file with no test, in its own form.
static NODE_FILE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^✔ \S+\.[cm]?[jt]sx? \([\d.]+ms\)$"));
/// A vitest or jest total.
static TESTS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^\s*Tests:?\s+(?:no tests|(?:\d+ [a-z ]+[,|] )*\d+ [a-z ]+(?:\(\d+\))?)\s*$")
});
/// A part of [`TESTS`] that counts tests that ran.
static RAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\d+) (?:passed|failed)"));
/// A mocha total.
static MOCHA: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+(\d+) (?:passing|failing)\b"));

/// A pipeline can return zero when the test command fails. Require a complete summary.
/// A test can print an isolated failure line as part of its own output.
static FAILED_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?mR)^(?:",
        // Node and TAP put the failure count after the pass count.
        r"ℹ pass \d+\r?\nℹ fail [1-9]\d*|",
        r"# pass \d+\r?\n# fail [1-9]\d*|",
        // Mocha can put a pending count between the two lines.
        r"[ \t]+\d+ passing(?: \([\d.]+[a-z]+\))?\r?\n",
        r"(?:[ \t]+\d+ pending\r?\n)?[ \t]+[1-9]\d* failing|",
        // An import error can fail a file or suite before the runner registers any tests.
        r"[ \t]*(?:Tests|Test Files)[ \t]+(?:\d+ (?:passed|skipped|todo) \| )*[1-9]\d* failed",
        r"(?: \| \d+ (?:passed|skipped|todo))* \(\d+\)|",
        // An error outside a test, such as an unhandled rejection.
        r"[ \t]*Tests[ \t]+[^\r\n]*\(\d+\)\r?\n[ \t]*Errors[ \t]+[1-9]\d* errors?|",
        r"[ \t]*(?:Tests|Test Suites):[ \t]+(?:\d+ (?:passed|skipped|todo), )*[1-9]\d* failed",
        r"(?:, \d+ (?:passed|skipped|todo))*, \d+ total",
        r")[ \t]*$"
    ))
});

/// Reads the output of a test command.
///
/// # Errors
///
/// As [`generic::exit_code`].
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let mut parsed = generic::exit_code(output, context)?;
    if output.status != Some(0) {
        return Ok(parsed);
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = without_colour(&text);
    match tests_run(&text) {
        Some(count) => parsed.examined = count,
        None => parsed.note = Some(UNCOUNTED.to_owned()),
    }
    if let Some(qm) = &context.spec.measure
        && let Some(line) = FAILED_SUMMARY
            .find(&text)
            .and_then(|hit| hit.as_str().lines().last())
    {
        parsed.findings.push(Finding {
            promoted_warning: false,
            test_id: None,
            columns: None,
            qm: qm.clone(),
            path: None,
            line: None,
            value: None,
            limit: None,
            message: format!(
                "The command exited with zero. The test summary reports {}",
                line.trim()
            ),
            fix: "Fix the failed tests. Make the script return the test command's exit code."
                .to_owned(),
        });
    }
    Ok(parsed)
}

/// True when the output says that there was no test to run. Vitest and jest then fail.
pub(super) fn ran_none(output: &ProgramOutput) -> bool {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let text = without_colour(&text);
    let has_no_file = || text.lines().any(says_no_file);
    tests_run(&text) == Some(0) && (output.status == Some(0) || has_no_file())
}

/// The line of vitest and jest when no file holds a test.
fn says_no_file(line: &str) -> bool {
    line.starts_with("No test files found") || line.starts_with("No tests found")
}

/// The tests that ran, over every summary in `text`; `None` when it holds no summary.
fn tests_run(text: &str) -> Option<u64> {
    let mut total: Option<u64> = None;
    let mut empty_files: u64 = 0;
    let mut last = "";
    for line in text.lines() {
        let counts: Vec<u64> = if TESTS.is_match(line) {
            numbers(&RAN, line)
        } else if says_no_file(line) {
            Vec::new()
        } else {
            let found = [&*NODE, &*MOCHA].map(|known| numbers(known, line)).concat();
            if found.is_empty() {
                empty_files = empty_files.saturating_add(u64::from(is_empty_file(last, line)));
                last = line;
                continue;
            }
            found
        };
        let sum = counts.into_iter().fold(0, u64::saturating_add);
        total = Some(total.unwrap_or(0).saturating_add(sum));
    }
    total.map(|count| count.saturating_sub(empty_files))
}

fn numbers(known: &Regex, line: &str) -> Vec<u64> {
    known
        .captures_iter(line)
        .filter_map(|found| found.get(1)?.as_str().parse().ok())
        .collect()
}

/// True when `line` is the pass that `node --test` gives a file with no test. In TAP the line
/// `before` it opens the file, and holds its tests when it has some.
fn is_empty_file(before: &str, line: &str) -> bool {
    if NODE_FILE.is_match(line) {
        return true;
    }
    before.strip_prefix("# Subtest: ").is_some_and(|name| {
        let is_file = [".js", ".mjs", ".cjs", ".ts", ".mts", ".cts"]
            .iter()
            .any(|extension| name.ends_with(extension));
        is_file
            && line
                .strip_prefix("ok ")
                .and_then(|rest| rest.split_once(" - "))
                .is_some_and(|(_, passed)| passed == name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::gates::ParseSpec;
    use crate::fixture::Fixture;
    use crate::parsers::sample;

    #[test]
    fn vitest_reports_one_test_twice_and_another_program_also_fails() {
        let fixture = Fixture::new("test_output_vitest");
        let spec = ParseSpec {
            parser: Some("test-output".to_owned()),
            measure: Some("QM-38".to_owned()),
            pattern: Some(r"^\s*(?:×|FAIL)\s+(?P<msg>\S.*[^:\s])\s*$".to_owned()),
            ..ParseSpec::default()
        };
        let context = ParseContext {
            spec: &spec,
            ..sample::context(fixture.root())
        };
        let text = " ❯ sum.test.ts (1 test | 1 failed) 4ms\n   × adds two prices 3ms\n\n\
                    ⎯⎯⎯ Failed Tests 1 ⎯⎯⎯\n\n FAIL  sum.test.ts > adds two prices\n\
                    AssertionError: expected 5 to be 6\n ❯ sum.test.ts:3:19\n\n\
                    ⎯⎯⎯\n Test Files  1 failed (1)\n Tests  1 failed (1)\nFAIL separate build\n";
        let output = sample::output(1, text.as_bytes(), b"");
        let findings = parse(&output, &context).unwrap().findings;
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(findings[0].message.contains("expected 5 to be 6"));
        assert_eq!(findings[0].line, Some(3));
        assert_eq!(findings[1].message, "separate build");
        let overlap = text
            .replace("3ms", "3ms\n   → unexpected build failure")
            .replace("FAIL separate build", "FAIL build");
        let mixed = sample::output(1, overlap.as_bytes(), b"");
        let kept = parse(&mixed, &context).unwrap().findings;
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(kept[1].message, "build");
    }

    #[test]
    fn a_zero_exit_cannot_hide_a_suite_that_failed_before_test_registration() {
        let fixture = Fixture::new("test_output_import");
        let spec = ParseSpec {
            parser: Some("test-output".to_owned()),
            measure: Some("QM-38".to_owned()),
            ..ParseSpec::default()
        };
        let context = ParseContext {
            spec: &spec,
            ..sample::context(fixture.root())
        };
        let results = [
            "Test Suites: 1 failed, 1 passed, 2 total\nTests: 1 passed, 1 total\n",
            " Test Files  1 failed | 1 passed (2)\n Tests  1 passed (1)\n",
            "Test Suites: 1 passed, 1 total\nTests: 1 passed, 1 total\n",
            " Test Files  1 passed (1)\n Tests  1 passed (1)\n",
            " Test Files  1 passed (1)\n Tests  1 passed (1)\n Errors  1 error\n",
        ]
        .map(|text| {
            let output = sample::output(0, text.as_bytes(), b"");
            let parsed = parse(&output, &context).unwrap();
            (parsed.examined, parsed.findings.len())
        });
        assert_eq!(results, [(1, 1), (1, 1), (1, 0), (1, 0), (1, 1)]);
    }

    #[test]
    fn a_zero_exit_cannot_hide_a_failed_test_summary() {
        let fixture = Fixture::new("test_output_pipeline");
        let spec = ParseSpec {
            parser: Some("test-output".to_owned()),
            measure: Some("QM-38".to_owned()),
            pattern: Some(r"^FAIL (?P<msg>.+)$".to_owned()),
            ..ParseSpec::default()
        };
        let context = ParseContext {
            spec: &spec,
            ..sample::context(fixture.root())
        };
        for (text, count) in [
            ("ℹ pass 0\nℹ fail 1\n", 1),
            ("# pass 2\r\n# fail 1\r\n", 3),
            ("      Tests  1 failed | 2 passed (3)\n", 3),
            ("Tests:       2 skipped, 1 failed, 3 total\n", 1),
            ("  0 passing (3ms)\n  1 pending\n  2 failing\n", 2),
            (
                "\x1b[31mTests  1 failed (1)\x1b[0m\nTests  1 passed (1)\n",
                2,
            ),
        ] {
            for (out, err) in [(text, ""), ("", text)] {
                let output = sample::output(0, out.as_bytes(), err.as_bytes());
                let parsed = parse(&output, &context).unwrap();
                assert_eq!(parsed.examined, count, "{text}");
                assert_eq!(parsed.findings.len(), 1, "{text}");
                assert_eq!(parsed.findings[0].qm, "QM-38");
                assert!(parsed.findings[0].message.contains("fail"), "{text}");
            }
        }
        for text in [
            "FAIL expected error in the example\nℹ pass 1\nℹ fail 0\n",
            "# fail 1\n# pass 1\n# fail 0\n",
            "  1 failing service\n  1 passing (2ms)\n",
            "Tests  1 failed request\nTests  1 passed (1)\n",
            "Tests:       0 failed, 1 passed, 1 total\n",
        ] {
            let output = sample::output(0, text.as_bytes(), b"");
            let parsed = parse(&output, &context).unwrap();
            assert!(parsed.findings.is_empty(), "{text}");
        }
    }

    #[test]
    fn each_known_runner_is_counted() {
        for (text, want) in [
            ("✔ adds (0.4ms)\nℹ tests 1\nℹ pass 1\nℹ fail 0\n", 1),
            (
                "﹣ x (0.2ms) # SKIP\nℹ tests 1\nℹ pass 0\nℹ fail 0\nℹ skipped 1\n",
                0,
            ),
            (
                "✔ src/a.test.mjs (28.4ms)\nℹ tests 1\nℹ pass 1\nℹ fail 0\n",
                0,
            ),
            (
                "# Subtest: src/a.test.js\nok 1 - src/a.test.js\n1..1\n# tests 1\n# pass 1\n# fail 0\n",
                0,
            ),
            (
                "# Subtest: a.test.js\n    # Subtest: adds\n    ok 1 - adds\nok 1 - a.test.js\n# pass 1\n# fail 0\n",
                1,
            ),
            (
                "# Subtest: adds\nok 1 - adds\n1..1\n# tests 1\n# pass 1\n# fail 0\n",
                1,
            ),
            (
                " Test Files  1 passed (1)\n      Tests  3 passed | 1 skipped (4)\n",
                3,
            ),
            (
                " Test Files  1 skipped (1)\n      Tests  2 skipped (2)\n",
                0,
            ),
            ("      Tests  1 todo (1)\n", 0),
            ("      Tests  no tests\n", 0),
            ("No test files found, exiting with code 0\n", 0),
            ("No tests found, exiting with code 0\n", 0),
            ("Tests:       1 skipped, 4 passed, 5 total\n", 4),
            ("Tests:       2 skipped, 2 total\n", 0),
            ("\n  2 passing (4ms)\n  1 pending\n", 2),
            ("\n  0 passing (1ms)\n  3 pending\n", 0),
            ("Tests:       2 total\nTests:       4 passed, 4 total\n", 4),
        ] {
            assert_eq!(tests_run(text), Some(want), "{text}");
        }
        for text in [
            "",
            "all good\n",
            "Tests are fun\n",
            "ran 4 passing grades\n",
        ] {
            assert_eq!(tests_run(text), None, "{text}");
        }
    }

    #[test]
    fn a_run_with_no_known_count_says_so() {
        let fixture = Fixture::new("test_output_unknown");
        let spec = ParseSpec {
            parser: Some("test-output".to_owned()),
            measure: Some("QM-38".to_owned()),
            ..ParseSpec::default()
        };
        let context = ParseContext {
            spec: &spec,
            ..sample::context(fixture.root())
        };
        let read =
            |status, text: &[u8]| parse(&sample::output(status, text, b""), &context).unwrap();
        let unknown = read(0, b"ok\n");
        assert_eq!(unknown.examined, 1);
        assert!(
            unknown
                .note
                .is_some_and(|note| note.contains("no test count"))
        );
        let coloured = read(
            0,
            b"\x1b[2m      Tests \x1b[22m \x1b[1m2 passed\x1b[22m (2)\n",
        );
        assert_eq!((coloured.examined, coloured.note), (2, None));
        assert_eq!(read(0, b"      Tests  2 skipped (2)\n").examined, 0);
        let failed = read(1, b"      Tests  2 skipped (2)\n");
        assert_eq!((failed.examined, failed.findings.len()), (1, 1));
    }
}
