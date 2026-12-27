//! The output of the module `unittest` of Python, and the tracebacks that others print too.

use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen};

/// The results at the end of a line of `-v`.
const RESULTS: [&str; 5] = [
    "ok",
    "FAIL",
    "ERROR",
    "expected failure",
    "unexpected success",
];

/// The file, the line and the function in `  File "a.py", line 3, in test_x`.
pub(super) fn frame(line: &str) -> Option<(&str, u32, &str)> {
    let rest = line.trim_start().strip_prefix("File \"")?;
    let (path, rest) = rest.split_once("\", line ")?;
    let (number, name) = match rest.split_once(" in ") {
        Some((number, name)) => (number.trim_end_matches(','), name),
        None => (rest, ""),
    };
    Some((path, number.trim().parse().ok()?, name))
}

/// The full name of a test and what follows, from `test_x (tests.test_a.Case.test_x)`.
fn name(line: &str) -> Option<(String, &str)> {
    let (method, rest) = line.split_once(" (")?;
    let (group, rest) = rest.split_once(')')?;
    let is_word = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_alphanumeric() || "_.<>".contains(c))
    };
    if !is_word(method) || !is_word(group) {
        return None;
    }
    // Before Python 3.11 the brackets had only the class.
    let is_full = group.rsplit('.').next() == Some(method);
    // `setUpClass (tests.test_a.Case)` is no test, and its class is what one runs.
    let is_whole = is_full || method.starts_with("setUp") || method.starts_with("tearDown");
    let name = if is_whole {
        group.to_owned()
    } else {
        format!("{group}.{method}")
    };
    Some((name, rest))
}

fn is_result(text: &str) -> bool {
    RESULTS.contains(&text) || text.starts_with("skipped ")
}

/// The number in `Ran 3 tests in 0.001s`.
fn ran(line: &str) -> Option<u64> {
    let (count, rest) = line.strip_prefix("Ran ")?.split_once(" test")?;
    rest.contains(" in ").then(|| count.parse().ok())?
}

/// Reads the runs of `unittest`.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let free = lines.free();
    let mut open: Option<String> = None;
    let mut before = "";
    let mut rows = free.iter().peekable();
    while let Some((at, line)) = rows.next() {
        let is_edge = before.starts_with("=====") && before.trim_matches('=').is_empty();
        let title = line.strip_prefix("FAIL: ");
        let title = title.or_else(|| line.strip_prefix("ERROR: "));
        before = line;
        if let Some(title) = title.filter(|_| is_edge) {
            lines.take(*at);
            let mut text = Vec::new();
            while let Some((row, said)) = rows.next_if(|(_, said)| !is_end(said, &text)) {
                lines.take(*row);
                text.push(*said);
            }
            seen.failed.push(failed(title, &text, places));
            continue;
        }
        if let Some(count) = ran(line) {
            seen.add_total(count);
            open = None;
            lines.take(*at);
        } else if let Some((name, rest)) = name(line) {
            let result = rest.split_once(" ... ").map(|(_, result)| result.trim());
            let is_verbose = rest.is_empty() || result.is_some();
            if is_verbose {
                lines.take(*at);
                let is_open = !result.is_some_and(is_result);
                open = is_open.then_some(name);
                seen.passed += u64::from(result == Some("ok"));
            }
        } else if open.is_some() {
            // The words about a test, or what it printed, stand before its result.
            let result = line
                .rsplit_once(" ... ")
                .map_or(*line, |(_, result)| result);
            if is_result(result.trim()) {
                seen.passed += u64::from(result.trim() == "ok");
                open = None;
                lines.take(*at);
            }
        }
    }
    if let Some(name) = open {
        seen.add_open(name);
    }
}

/// True for the line that ends a failure whose lines so far are `text`: the edge of the next one,
/// or the edge before the counts. The first edge stands below the title.
fn is_end(line: &str, text: &[&str]) -> bool {
    let is_edge = |edge: char| line.len() >= 70 && line.trim_matches(edge).is_empty();
    let has_edge = text.iter().any(|said| said.starts_with("-----"));
    is_edge('=') || (is_edge('-') && has_edge)
}

fn failed(title: &str, text: &[&str], places: &Places<'_>) -> FailedTest {
    let (mut full, rest) = name(title).unwrap_or_else(|| (title.to_owned(), ""));
    let method = full.rsplit('.').next().unwrap_or_default().to_owned();
    // A subtest has its values behind the name.
    full.push_str(rest.trim_end());
    FailedTest {
        name: full,
        cause: cause(text, places, Some(&method)).unwrap_or_default(),
    }
}

/// Why a test failed, from a traceback. It is placed in the function `test`, else in the last
/// function of the project.
pub(super) fn cause(text: &[&str], places: &Places<'_>, test: Option<&str>) -> Option<Cause> {
    let last = text.iter().rposition(|line| frame(line).is_some())?;
    let frames: Vec<_> = text.iter().filter_map(|line| frame(line)).collect();
    let of_test = frames.iter().rfind(|(_, _, name)| Some(*name) == test);
    let own = of_test.or_else(|| frames.iter().rfind(|(path, _, _)| places.is_own(path)));
    let place = own.or(frames.last());
    let place = place.map(|(path, line, _)| (places.find(path), *line));
    let is_error = |line: &&&str| !line.is_empty() && !line.starts_with(' ');
    let error = text[last + 1..].iter().find(is_error)?;
    let error = error.strip_prefix("AssertionError: ").unwrap_or(error);
    Some(Cause::new(error).at(place))
}
