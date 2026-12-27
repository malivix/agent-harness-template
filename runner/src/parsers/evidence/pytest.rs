//! The output of pytest: the lines of `-v`, the failures and the short summary.

use std::path::PathBuf;

use super::cause::cut;
use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen, unittest};

/// The results in a line of `-v`.
const RESULTS: [&str; 6] = [
    " PASSED", " FAILED", " ERROR", " SKIPPED", " XFAIL", " XPASS",
];

/// How the interpreter starts when it breaks.
const FATAL: &str = "Fatal Python error: ";

/// What stands before the lines that tell the error.
const ERROR: &str = "E  ";

/// The parts of an output of pytest.
#[derive(Default)]
struct Run<'a> {
    /// The tests with their result. The last one can have none.
    verbose: Vec<(&'a str, Option<&'a str>)>,
    /// The failed tests and the start of their reasons, from the short summary.
    summary: Vec<(&'a str, &'a str)>,
    /// The title of each failure and its text.
    sections: Vec<(&'a str, Vec<&'a str>)>,
    /// The part of the output.
    part: Part,
    total: Option<u64>,
    passed: u64,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Tests,
    Failures,
    Summary,
}

/// The words in `======= FAILURES =======`.
fn title<'a>(line: &'a str, edge: &str) -> Option<&'a str> {
    let line = line.trim_end();
    let inside = line.strip_prefix(edge)?.trim_matches(edge.chars().next()?);
    let own = inside.strip_prefix(' ')?.strip_suffix(' ')?;
    (!own.trim().is_empty()).then_some(own)
}

/// The test in `tests/test_a.py::test_x PASSED`, and its result.
fn verbose(line: &str) -> Option<(&str, Option<&str>)> {
    // With xdist the worker and the result stand first.
    if let Some((_, rest)) = line.strip_prefix("[gw").and_then(|it| it.split_once("] ")) {
        let mut words = rest.trim_start_matches(|char| "[]% 0123456789".contains(char));
        let result = RESULTS.iter().find(|word| words.starts_with(word.trim()))?;
        words = words[result.len() - 1..].trim();
        return words.contains(".py::").then_some((words, Some(*result)));
    }
    let (file, _) = line.split_once(".py::")?;
    if file.contains(char::is_whitespace) || file.starts_with("::") {
        return None;
    }
    let result = RESULTS.iter().filter_map(|word| {
        let at = line.rfind(word)?;
        let rest = &line[at + word.len()..];
        (rest.is_empty() || rest.starts_with(' ')).then_some((at, *word))
    });
    if let Some((at, word)) = result.max() {
        return Some((line[..at].trim(), Some(word)));
    }
    // A name can have a space in its brackets. What the test printed can follow it.
    let end = match line.find('[') {
        Some(open) => line[open..].find("] ").map(|close| open + close + 1),
        None => line.find(' '),
    };
    Some((line[..end.unwrap_or(line.len())].trim(), None))
}

/// The counts in `7 failed, 2 passed in 0.03s`.
fn counts(line: &str) -> Option<(u64, u64)> {
    let (counts, time) = line.trim_matches(['=', ' ']).rsplit_once(" in ")?;
    time.starts_with(|char: char| char.is_ascii_digit())
        .then_some(())?;
    let (mut ran, mut passed) = (0_u64, 0);
    for part in counts.split(", ") {
        let (number, word) = part.split_once(' ')?;
        let number: u64 = number.parse().ok()?;
        if word == "passed" {
            passed = number;
        }
        if matches!(word, "passed" | "failed" | "error" | "errors") {
            ran = ran.saturating_add(number);
        }
    }
    Some((ran, passed))
}

impl<'a> Run<'a> {
    /// Reads `line` and says whether it belongs to pytest.
    fn read(&mut self, line: &'a str) -> bool {
        if let Some(name) = title(line, "===") {
            self.part = match name {
                "FAILURES" | "ERRORS" => Part::Failures,
                "short test summary info" => Part::Summary,
                _ => Part::Tests,
            };
        }
        if self.part != Part::Failures
            && let Some((ran, passed)) = counts(line)
        {
            self.total = Some(ran).filter(|ran| *ran > 0);
            self.passed = passed;
            self.part = Part::Tests;
            return true;
        }
        match self.part {
            Part::Tests => self.test(line),
            Part::Failures => {
                if let Some(name) = title(line, "___") {
                    self.sections.push((name, Vec::new()));
                } else if let Some((_, text)) = self.sections.last_mut() {
                    text.push(line);
                }
                true
            }
            Part::Summary => {
                let of_test = line.strip_prefix("FAILED ");
                let of_test = of_test.or_else(|| line.strip_prefix("ERROR "));
                if let Some(own) = of_test {
                    self.summary
                        .push(own.split_once(" - ").unwrap_or((own, "")));
                }
                true
            }
        }
    }

    fn test(&mut self, line: &'a str) -> bool {
        let count = line.split_once("collected ").map(|(_, rest)| rest);
        let count = count.and_then(|rest| rest.split_once(" item"));
        if let Some((number, _)) = count {
            self.total = number.parse().ok();
            return true;
        }
        let Some((name, result)) = verbose(line) else {
            return false;
        };
        self.passed += u64::from(result == Some(RESULTS[0]));
        self.verbose.push((name, result));
        true
    }

    /// The failed tests with the start of their reasons.
    fn failed(&self) -> Vec<(&'a str, &'a str)> {
        if !self.summary.is_empty() {
            return self.summary.clone();
        }
        let is_failed = |result: Option<&str>| matches!(result, Some(" FAILED" | " ERROR"));
        let mut failed: Vec<_> = self
            .verbose
            .iter()
            .filter(|(_, it)| is_failed(*it))
            .collect();
        failed.dedup_by_key(|(name, _)| *name);
        if failed.is_empty() {
            return self.sections.iter().map(|(name, _)| (*name, "")).collect();
        }
        failed.into_iter().map(|(name, _)| (*name, "")).collect()
    }

    /// Takes the text of the failure of `name`.
    fn section(&mut self, name: &str) -> Option<Vec<&'a str>> {
        let own = name.split_once("::").map_or(name, |(_, own)| own);
        let own = own.replace("::", ".");
        let is_own = |title: &str| {
            title == own
                || title == name
                || title
                    .strip_prefix("ERROR ")
                    .is_some_and(|rest| rest.rsplit(' ').next() == Some(own.as_str()))
        };
        let same = |(title, _): &(&str, Vec<&str>)| is_own(title);
        // Two files can have a test of one name. Both lists have the same order.
        let at = self.sections.iter().position(same)?;
        let (title, text) = self.sections.get_mut(at)?;
        *title = "";
        Some(std::mem::take(text))
    }
}

/// Reads the runs of pytest.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let mut run = Run::default();
    let mut fatal = None;
    for (at, line) in lines.free() {
        if let Some((_, why)) = line.split_once(FATAL) {
            fatal = Some((at, why));
            run.part = Part::Tests;
        }
        if run.read(line) {
            lines.take(at);
        }
    }
    let crashed = fatal.and_then(|(at, why)| crashed(lines, places, (at, why), &run));
    let is_pytest = !run.verbose.is_empty() || !run.summary.is_empty() || !run.sections.is_empty();
    if !is_pytest && crashed.is_none() && run.total.is_none() {
        return;
    }
    seen.add_total(run.total.unwrap_or(0));
    seen.passed += run.passed;
    for (name, _) in run.verbose.iter().filter(|(_, result)| result.is_none()) {
        let has_result = |(own, result): &(&str, Option<&str>)| own == name && result.is_some();
        let is_crashed = crashed.as_ref().is_some_and(|test| test.name == *name);
        if !run.verbose.iter().any(has_result) && !is_crashed {
            seen.add_open((*name).to_owned());
        }
    }
    seen.failed.extend(crashed);
    for (name, reason) in run.failed() {
        let file = name.split_once("::").map_or(name, |(file, _)| file);
        let text = run.section(name).unwrap_or_default();
        let read = cause(&text, places, Some(file));
        let read = read.or_else(|| unittest::cause(&text, places, None));
        seen.failed.push(FailedTest {
            name: name.to_owned(),
            cause: read.unwrap_or_else(|| Cause::new(reason)),
        });
    }
}

/// The test that broke the interpreter: the last one of `-v`, else the first function in the
/// traceback that looks like a test.
fn crashed(
    lines: &mut Lines<'_>,
    places: &Places<'_>,
    (start, why): (usize, &str),
    run: &Run<'_>,
) -> Option<FailedTest> {
    let mut frames = Vec::new();
    for (at, line) in lines.free() {
        if at < start {
            continue;
        }
        let frame = unittest::frame(line);
        let is_part = frame.is_some() || at == start || line.is_empty() || line.contains("hread ");
        if !is_part {
            break;
        }
        lines.take(at);
        frames.extend(frame);
    }
    let open = run.verbose.last().filter(|(_, result)| result.is_none());
    let open = open.map(|(name, _)| *name);
    let own = open.map(|name| name.rsplit("::").next().unwrap_or(name));
    let own = own.map(|name| name.split('[').next().unwrap_or(name));
    let is_test = |name: &str| own.map_or_else(|| name.starts_with("test"), |own| own == name);
    let frame = frames.iter().find(|(_, _, name)| is_test(name));
    let name = open.or(frame.map(|(_, _, name)| *name))?;
    let place = frame.map(|(path, line, _)| (places.find(path), *line));
    Some(FailedTest {
        name: name.to_owned(),
        cause: Cause::new(&format!("it stopped Python: {why}")).at(place),
    })
}

/// The file and the line at the start of `tests/test_a.py:5: AssertionError`.
fn place(line: &str) -> Option<(&str, u32)> {
    let (path, rest) = line.split_once(".py:")?;
    let (number, _) = rest.split_once(':')?;
    let line_number = number.parse().ok()?;
    let path = &line[..path.len() + ".py".len()];
    (!path.starts_with([' ', '>'])).then_some((path, line_number))
}

/// Why a test failed, from the text of its failure. `file` is the file of the test: a failure in a
/// helper is placed where the test calls it.
pub(super) fn cause(text: &[&str], places: &Places<'_>, file: Option<&str>) -> Option<Cause> {
    let errors = text.iter().filter(|line| line.starts_with(ERROR));
    let last = errors.clone().next_back()?;
    // With a chain of errors the last group tells the one that failed the test.
    let end = text.iter().rposition(|line| line == last)?;
    let before = text[..end]
        .iter()
        .rposition(|line| !line.starts_with(ERROR));
    let own = &text[before.map_or(0, |at| at + 1)..=end];
    let own: Vec<&str> = own.iter().map(|line| line[ERROR.len()..].trim()).collect();
    let mut found = text.iter().filter_map(|line| place(line));
    let first = found.clone().next();
    let of_test = file.and_then(|file| found.find(|(path, _)| *path == file));
    // The files that pytest and Python run to load a test file are not at fault.
    let of_project = || {
        let mut all = text.iter().filter_map(|line| place(line));
        all.find(|(path, _)| places.is_own(path))
    };
    // A file that Python cannot read has its place in the error itself.
    let unread = own.first().and_then(|line| unittest::frame(line));
    if let Some((path, line, _)) = unread {
        let error = own.last().copied().unwrap_or_default();
        return Some(Cause::new(error).at(Some((places.find(path), line))));
    }
    let place = of_test.or_else(of_project).or(first);
    let place = place.map(|(path, line)| -> (PathBuf, u32) { (places.find(path), line) });
    Some(Cause::new(&reason(&own)).at(place))
}

/// The error on one line: its first line, the comparison below it, and what the values are.
fn reason(error: &[&str]) -> String {
    let error: Vec<&str> = error
        .iter()
        .copied()
        .filter(|line| !line.is_empty())
        .collect();
    let Some(first) = error.first() else {
        return String::new();
    };
    let mut text = cut(first.strip_prefix("AssertionError: ").unwrap_or(first), 160);
    if let Some(compared) = error.get(1).filter(|line| line.starts_with("assert ")) {
        text = format!("{text}: {}", cut(compared, 160));
    }
    let wheres = error.iter().filter(|line| line.starts_with("+  where "));
    let wheres = wheres.map(|line| cut(line.trim_start_matches("+  "), 80));
    let at = error.iter().position(|line| *line == "Differing items:");
    let differs = at.and_then(|at| error.get(at + 1));
    let index = error.iter().find(|line| line.starts_with("At index "));
    let differs = differs
        .or(index)
        .map(|line| format!("differs: {}", cut(line, 120)));
    for more in wheres.take(1).chain(differs) {
        text = format!("{text}, {more}");
    }
    text
}
