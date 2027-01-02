//! What the output of a test runner says about its tests: which failed, where and why, which never
//! ended, and which signal ended a test program.
//!
//! It reads the text of `cargo test`, `cargo nextest`, pytest, `unittest`, `go test`, vitest and
//! `node --test`, also when a time limit cut it. Text that no reader knows gives nothing, and the step falls back
//! to its `pattern` or to what the program printed last. The reports in `JUnit` XML have the same
//! texts in their failures, so the readers take them too.
//!
//! A failed test can print the output of another runner. So each reader leaves out the lines that
//! one before it has read.

mod build_time;
mod cause;
mod failed_test;
mod go;
mod libtest;
mod lines;
mod nextest;
mod node;
mod places;
mod pytest;
mod signal;
mod tests_seen;
mod unittest;
mod vitest;

#[cfg(test)]
mod tests;

pub use build_time::BuildTime;
pub use failed_test::FailedTest;
pub use tests_seen::TestsSeen;

pub(crate) use cause::Cause;
pub(crate) use signal::{named as named_signal, of_exit_code};

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::parsers::generic::TEST_FIX;
use crate::record::Finding;
use lines::Lines;
use places::Places;

/// What a finding says about a test that still ran when something else stopped the run.
const NEVER_ENDED: &str = "it had not ended when the run was stopped";

/// Reads all that `output` says about tests.
#[must_use]
pub fn read(output: &ProgramOutput, context: &ParseContext<'_>) -> TestsSeen {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let text = format!("{stdout}\n{stderr}");
    let text = super::test_output::without_colour(&text);
    let places = Places::new(context.root, context.folder);
    let mut lines = Lines::new(&text);
    let mut seen = TestsSeen {
        build: libtest::build(&lines),
        ..TestsSeen::default()
    };
    for reader in [
        nextest::read,
        libtest::read,
        pytest::read,
        unittest::read,
        go::read,
        vitest::read,
        node::read,
    ] {
        reader(&mut lines, &places, &mut seen);
    }
    seen.read_lines = lines.used();
    seen
}

/// The findings of a run that failed, or `None` when no reader knows its output. Those of tests
/// that never ended stand first.
pub(crate) fn findings(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
    qm: &str,
) -> Option<(CheckOutput, TestsSeen)> {
    if output.status == Some(0) {
        return None;
    }
    let seen = read(output, context);
    let endless = seen.slow.iter().map(|name| FailedTest {
        name: name.clone(),
        cause: Cause::new(NEVER_ENDED),
    });
    let all = endless.chain(seen.failed.iter().cloned());
    let findings: Vec<Finding> = all.map(|test| finding(&test, qm)).collect();
    if findings.is_empty() {
        return None;
    }
    let found = CheckOutput {
        // Without an exit code the step has no result.
        examined: output.status.map_or(0, |_| seen.total.unwrap_or(0).max(1)),
        findings,
        ..CheckOutput::default()
    };
    Some((found, seen))
}

/// Separate class and name before formatting the diagnostic. A missing
/// test name cannot identify a failure, even when the class is known.
pub(super) fn test_id(class: &str, name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return None;
    }
    let key = format!("{}:{class}{name}", class.len());
    Some(crate::sha256::hex(key.as_bytes()))
}

/// The finding of one failed test.
fn finding(test: &FailedTest, qm: &str) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: test_id("", &test.name),
        columns: None,
        qm: qm.to_owned(),
        path: test.cause.path.clone(),
        line: test.cause.line,
        value: None,
        limit: None,
        message: test.message(),
        fix: TEST_FIX.to_owned(),
    }
}

/// Why a test failed, from the words of its failure in a `JUnit` report. `group` is what the report
/// calls the class of the test, which is the package of a Go test.
pub(crate) fn cause_in(
    context: &ParseContext<'_>,
    group: &str,
    (message, body): (&str, &str),
) -> Cause {
    let places = Places::new(context.root, context.folder);
    let body = super::test_output::without_colour(body);
    let lines: Vec<&str> = body.lines().collect();
    let read = libtest::cause(&lines, &places)
        .or_else(|| pytest::cause(&lines, &places, None))
        .or_else(|| go::cause(&lines, &places, group))
        .or_else(|| vitest::cause(&lines, &places, group))
        .or_else(|| unittest::cause(&lines, &places, None));
    read.unwrap_or_else(|| {
        let mut words = [message, &body].into_iter().flat_map(str::lines);
        // gotestsum says `Failed` about each failure, and Go adds the frame of its test.
        let is_frame = |line: &str| line.starts_with("=== ") || line.trim().starts_with("--- ");
        let own = words.find(|line| !matches!(line.trim(), "" | "Failed") && !is_frame(line));
        Cause::new(own.unwrap_or_default())
    })
}
