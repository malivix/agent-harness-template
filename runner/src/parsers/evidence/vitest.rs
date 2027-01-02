//! The output of vitest.

use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen, cause::cut};

/// How a failure starts. Jest has one space behind it and gives no test there.
const FAIL: &str = " FAIL  ";

/// The test in ` FAIL  src/a.test.ts > adds`, or the file that could not be loaded.
fn failure(line: &str) -> Option<(&str, &str)> {
    let name = line.strip_prefix(FAIL)?.trim();
    // The project belongs in the test name but not in the file path.
    let own = name
        .strip_prefix('|')
        .and_then(|it| it.split_once("| "))
        .map_or(name, |(_, rest)| rest.trim_start());
    if let Some((file, _)) = own.split_once(" [ ") {
        return Some((file, file));
    }
    let (file, _) = own.split_once(" > ")?;
    // A type test has its line behind the file.
    let file = match file.rsplit_once(':') {
        Some((path, number)) if number.parse::<u32>().is_ok() => path,
        _ => file,
    };
    Some((name, file))
}

/// The number in `Tests  1 failed | 2 passed (3)`: those that failed or passed, and those that
/// passed.
fn counts(line: &str) -> Option<(u64, u64)> {
    let rest = line.trim_start().strip_prefix("Tests  ")?;
    let (counts, _) = rest.trim().rsplit_once(" (")?;
    let number = |word: &str| {
        let part = counts.split(" | ").find_map(|part| part.strip_suffix(word));
        part.map_or(Some(0), |number| number.trim().parse::<u64>().ok())
    };
    let (failed, passed) = (number(" failed")?, number(" passed")?);
    Some((failed.saturating_add(passed), passed))
}

/// Tests with one error, which stand together above its text.
#[derive(Default)]
struct Block<'a> {
    /// The name and the file of each test.
    tests: Vec<(&'a str, &'a str)>,
    text: Vec<&'a str>,
}

impl Block<'_> {
    /// Its failed tests. It is empty then.
    fn close(&mut self, places: &Places<'_>) -> Vec<FailedTest> {
        let Self { tests, text } = std::mem::take(self);
        let failed = |(name, file): (&str, &str)| FailedTest {
            name: name.to_owned(),
            cause: cause(&text, places, file).unwrap_or_default(),
        };
        tests.into_iter().map(failed).collect()
    }
}

/// Reads the runs of vitest.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let mut block = Block::default();
    let mut failed = Vec::new();
    for (at, line) in lines.free() {
        if let Some((ran, passed)) = counts(line) {
            failed.extend(block.close(places));
            seen.add_total(ran);
            seen.passed += passed;
        } else if let Some(test) = failure(line) {
            if block.text.iter().any(|said| !said.trim().is_empty()) {
                failed.extend(block.close(places));
            }
            block.tests.push(test);
        } else if line.starts_with("⎯⎯") {
            failed.extend(block.close(places));
        } else if !block.tests.is_empty() {
            block.text.push(line);
        } else {
            continue;
        }
        lines.take(at);
    }
    failed.extend(block.close(places));
    // The progress line and the later explanation name the same test.
    // A partial summary may still leave other failures without an explanation.
    combine(&mut failed, marked(lines));
    seen.failed.extend(failed);
}

/// Match each progress line to at most one explanation, in occurrence order.
fn combine(failed: &mut Vec<FailedTest>, progress: Vec<FailedTest>) {
    let mut reasons = std::collections::BTreeMap::<_, Vec<_>>::new();
    for test in failed.iter_mut().rev() {
        reasons
            .entry(test.name.as_str())
            .or_default()
            .push(&mut test.cause);
    }
    let mut rest = Vec::new();
    for test in progress {
        if let Some(cause) = reasons.get_mut(test.name.as_str()).and_then(Vec::pop) {
            if cause.reason.is_empty() {
                cause.reason = test.cause.reason;
            }
        } else {
            rest.push(test);
        }
    }
    failed.extend(rest);
}

/// The failed tests of a run that was stopped before it told the failures: a file, below it
/// `× <test> 3ms`, and below that `→ <reason>`.
fn marked(lines: &mut Lines<'_>) -> Vec<FailedTest> {
    let mut failed: Vec<FailedTest> = Vec::new();
    let mut file = None;
    for (at, line) in lines.free() {
        let own = line.trim_start();
        if let Some(rest) = own.strip_prefix("❯ ")
            && let Some((path, counts)) = rest.split_once(" (")
            && counts.contains(" failed)")
        {
            file = Some(path);
        } else if let Some(name) = own.strip_prefix("× ").filter(|_| file.is_some()) {
            let name = match name.rsplit_once(' ') {
                Some((name, time)) if time.ends_with("ms") => name,
                _ => name,
            };
            let name = format!("{} > {}", file.unwrap_or_default(), name.trim());
            failed.push(FailedTest {
                name,
                cause: Cause::default(),
            });
        } else if let Some(reason) = own.strip_prefix("→ ")
            && let Some(test) = failed.last_mut()
        {
            test.cause = Cause::new(reason);
        } else {
            continue;
        }
        lines.take(at);
    }
    failed
}

/// Why a test failed, from the text below it. It is placed in the file of the test, or where the
/// error is.
pub(super) fn cause(text: &[&str], places: &Places<'_>, file: &str) -> Option<Cause> {
    let frames = text.iter().filter_map(|line| frame(line));
    let frames: Vec<(&str, u32)> = frames.collect();
    let is_test = |(path, _): &&(&str, u32)| *path == file || path.ends_with(&format!("/{file}"));
    let place = frames.iter().find(is_test).or(frames.first());
    let first = text.iter().map(|line| line.trim());
    let first = first
        .clone()
        .find(|line| !line.is_empty() && !line.starts_with('❯'))?;
    // Only vitest marks its frames so.
    let is_vitest = !frames.is_empty() || text.iter().any(|line| line.trim() == "+ Received");
    if !is_vitest && !file.contains(".test.") && !file.contains(".spec.") {
        return None;
    }
    let mut reason = cut(first.strip_prefix("AssertionError: ").unwrap_or(first), 200);
    // The words of a comparison have both values, unless vitest cut them.
    let has_values = reason.starts_with("expected ") && !reason.contains('…');
    if let Some((expected, received)) = difference(text).filter(|_| !has_values) {
        let (expected, received) = super::cause::values(expected, received);
        reason = format!("{reason} (expected: {expected}, received: {received})");
    }
    let place = place.map(|(path, line)| (places.find(path), *line));
    Some(Cause::new(&reason).at(place))
}

/// The file and the line in ` ❯ throwDeep src/a.test.ts:40:3`.
fn frame(line: &str) -> Option<(&str, u32)> {
    let own = line.trim_start().strip_prefix("❯ ")?;
    let mut parts = own.trim_end().rsplitn(3, ':');
    parts.next()?.parse::<u32>().ok()?;
    let number = parts.next()?.parse().ok()?;
    let path = parts.next()?;
    // The function stands before the file.
    let path = path.rsplit_once(' ').map_or(path, |(_, path)| path);
    Some((path, number))
}

/// The first line that only the expected value has, and the first that only the received one has.
fn difference<'a>(text: &[&'a str]) -> Option<(&'a str, &'a str)> {
    let start = text.iter().position(|line| line.trim() == "+ Received")?;
    let first = |mark: char| {
        let mut own = text[start + 1..].iter();
        own.find_map(|line| line.trim_start().strip_prefix(mark))
            .map(|line| line.trim().trim_end_matches(','))
    };
    Some((first('-')?, first('+')?))
}
