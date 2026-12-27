//! The output of `cargo nextest run`. Its `JUnit` report has more, but a run that is stopped writes
//! none.

use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen, libtest};

/// The status and the test in a line such as `FAIL [   0.009s] (1/8) demo tests::adds`.
fn status(line: &str) -> Option<(&str, &str)> {
    let line = line.strip_prefix(' ')?.trim_start();
    let (label, rest) = line.split_once(" [")?;
    let is_label = |char: char| char.is_ascii_uppercase() || char.is_ascii_digit() || char == ' ';
    let is_status = label.starts_with(|char: char| char.is_ascii_uppercase())
        && label
            .chars()
            .all(|char| is_label(char) || "+-/".contains(char));
    let (_, name) = rest.split_once("s] ").filter(|_| is_status)?;
    let name = name.trim_start();
    let name = match name.strip_prefix('(').and_then(|it| it.split_once(") ")) {
        Some((_, name)) => name,
        None => name,
    };
    // `TRY 2 FAIL` is a second attempt.
    let label = match label.strip_prefix("TRY ").and_then(|it| it.split_once(' ')) {
        Some((_, label)) => label,
        None => label,
    };
    Some((label, name.trim()))
}

/// The number in `Starting 8 tests across 1 binary`.
fn started(line: &str) -> Option<u64> {
    let (count, rest) = line.trim().strip_prefix("Starting ")?.split_once(' ')?;
    let is_run = rest.starts_with("tests across ") || rest.starts_with("test across ");
    is_run.then(|| count.parse().ok())?
}

/// Reads the runs of nextest.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let mut is_run = false;
    // The label, the test and what it printed.
    let mut tests: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    for (at, line) in lines.free() {
        if let Some(count) = started(line) {
            seen.add_total(count);
            is_run = true;
        } else if !is_run {
            continue;
        } else if line.trim_start().starts_with("Summary [") {
            // The failed tests stand there again.
            is_run = false;
        } else if let Some((label, name)) = status(line) {
            tests.push((label, name, Vec::new()));
        } else if let Some((_, _, text)) = tests.last_mut().filter(|_| line.starts_with(' ')) {
            text.push(line);
        }
        lines.take(at);
    }
    let mut failed: Vec<FailedTest> = Vec::new();
    for (label, name, text) in tests {
        if matches!(label, "SLOW" | "TERMINATING") {
            seen.add_open(name.to_owned());
            continue;
        }
        if matches!(label, "START" | "RETRY" | "DELAY") {
            continue;
        }
        seen.open.retain(|open| open != name);
        failed.retain(|test| test.name != name);
        let has_passed = matches!(label, "PASS" | "LEAK") || label.starts_with("FLAKY");
        seen.passed += u64::from(has_passed);
        if !has_passed {
            let cause = cause(label, &text, places);
            let name = name.to_owned();
            failed.push(FailedTest { name, cause });
        }
    }
    seen.slow.extend(seen.open.iter().cloned());
    let (signals, others): (Vec<_>, Vec<_>) = failed
        .into_iter()
        .partition(|test| test.cause.reason.contains("stopped it"));
    seen.failed.extend(signals);
    seen.failed.extend(others);
}

fn cause(label: &str, text: &[&str], places: &Places<'_>) -> Cause {
    let read = libtest::cause(text, places);
    if let Some(name) = label.strip_prefix("SIG") {
        let is_overflow = text
            .iter()
            .any(|line| line.contains("overflowed its stack"));
        let what = if is_overflow {
            "it overflowed its stack, and "
        } else {
            ""
        };
        let number = text.iter().find_map(|line| {
            let (_, rest) = line.split_once("aborted with signal ")?;
            rest.split(':').next()?.trim().parse().ok()
        });
        let signal = number.map_or_else(|| format!("SIG{name}"), super::signal::named);
        let mut own = read.unwrap_or_default();
        own.reason = format!("{what}{signal} stopped it");
        return own;
    }
    read.unwrap_or_else(|| match label {
        "TIMEOUT" => Cause::new("it reached the time limit that nextest has for a test"),
        "FAIL" => Cause::default(),
        _ => Cause::new(&format!("nextest says {label}")),
    })
}
