//! The output of `cargo test`: the test harness of Rust, and what Cargo says around it.

use std::time::Duration;

use super::cause::values;
use super::lines::Lines;
use super::places::Places;
use super::{BuildTime, Cause, FailedTest, TestsSeen, signal};

/// What `--should-panic` tests and slow tests have behind their name.
const PANICS: &str = " - should panic";
const SLOW: &str = " has been running for over ";

/// How long Cargo compiled.
pub(super) fn build(lines: &Lines<'_>) -> BuildTime {
    let mut time = Duration::ZERO;
    let mut last = BuildTime::None;
    for (_, line) in lines.free() {
        let line = line.trim_start();
        if line.starts_with("Compiling ") {
            last = BuildTime::Open;
        } else if line.starts_with("Finished ")
            && let Some((_, took)) = line.split_once(" target(s) in ")
        {
            time += duration(took).unwrap_or_default();
            last = BuildTime::Took(time);
        }
    }
    last
}

/// `1m 27s` or `0.03s`.
fn duration(text: &str) -> Option<Duration> {
    let mut all = Duration::ZERO;
    for part in text.split_whitespace() {
        let unit = part.chars().last()?;
        let number: f64 = part[..part.len() - unit.len_utf8()].parse().ok()?;
        let seconds = match unit {
            'h' => number * 3600.0,
            'm' => number * 60.0,
            's' => number,
            _ => return None,
        };
        all += Duration::try_from_secs_f64(seconds).ok()?;
    }
    Some(all)
}

/// A run of the test programs, as far as it is read.
#[derive(Default)]
struct Run<'a> {
    failed: Vec<FailedTest>,
    /// Said to be slow, without a result so far.
    slow: Vec<&'a str>,
    /// Its name stands on the last line of its program, without a result.
    pending: Option<&'a str>,
    /// The tests of the present program that have no result.
    left: u64,
    /// The same of the programs before it, which a signal ended, and the test that it names.
    lost: u64,
    lost_name: Option<&'a str>,
    total: u64,
    passed: u64,
    /// How many tests of the present program have a line with their result. With `-q` none has.
    listed: u64,
    /// The failed test whose output is read.
    section: Option<(&'a str, Vec<&'a str>)>,
}

impl<'a> Run<'a> {
    /// True when the output of the failed test `name` can start here. A test that starts another
    /// runner prints such lines too, with names that this program does not have.
    fn has_failed(&self, name: &str) -> bool {
        self.listed == 0 || self.failed.iter().any(|test| test.name == name)
    }

    /// True when `next`, the line below `failures:`, is the first name of the list at the end.
    fn is_list(&self, next: &str) -> bool {
        let name = next.strip_prefix("    ").unwrap_or_default();
        let is_open = self.section.as_ref().is_some_and(|(own, _)| *own == name);
        is_open || self.failed.iter().any(|test| test.name == name)
    }

    /// Reads `line`, above `next`, and says whether it belongs to a test.
    fn read(&mut self, (line, next): (&'a str, &str), places: &Places<'_>) -> bool {
        if let Some(name) = section(line).filter(|name| self.has_failed(name)) {
            self.close(places);
            self.section = Some((name, Vec::new()));
            return true;
        }
        let is_open = self.section.is_some();
        let is_end = line == "failures:" && (!is_open || self.is_list(next));
        if is_end || (!is_open && line.starts_with("test result: ")) {
            self.close(places);
            return true;
        }
        if let Some((_, text)) = &mut self.section {
            text.push(line);
            return true;
        }
        if let Some(count) = started(line) {
            self.lost = self.lost.saturating_add(self.left);
            if self.lost_name.is_none() {
                self.lost_name = self.pending;
            }
            self.left = count;
            self.total = self.total.saturating_add(count);
            self.pending = None;
            self.listed = 0;
            return true;
        }
        self.result(line)
    }

    /// Reads a line about the result of one test.
    fn result(&mut self, line: &'a str) -> bool {
        if self.total == 0 {
            return false;
        }
        if let Some((name, _)) = line
            .strip_prefix("test ")
            .and_then(|it| it.split_once(SLOW))
        {
            self.slow.push(name);
            return true;
        }
        let of_test = line.strip_prefix("test ");
        let (name, result) = match (of_test.and_then(|it| it.split_once(" ... ")), self.pending) {
            (Some(own), _) => own,
            // What the test printed itself stands between its name and its result.
            (None, Some(name)) => (name, line),
            (None, None) => return false,
        };
        let name = name.strip_suffix(PANICS).unwrap_or(name);
        let is = |word: &str| {
            let rest = result.strip_prefix(word);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ',']))
        };
        let (has_passed, has_failed) = (is("ok"), is("FAILED"));
        if !has_passed && !has_failed && !is("ignored") {
            self.pending = Some(name);
            return of_test.is_some();
        }
        self.pending = None;
        self.left = self.left.saturating_sub(1);
        self.listed += 1;
        self.passed += u64::from(has_passed);
        self.slow.retain(|slow| *slow != name);
        if has_failed {
            self.failed.push(FailedTest {
                name: name.to_owned(),
                cause: Cause::default(),
            });
        }
        true
    }

    /// Gives what a failed test printed to that test.
    fn close(&mut self, places: &Places<'_>) {
        let Some((name, text)) = self.section.take() else {
            return;
        };
        let mut read = cause(&text, places).unwrap_or_else(|| {
            let said = text.iter().find(|line| !line.trim().is_empty());
            Cause::new(said.copied().unwrap_or_default())
        });
        if let Some(place) = place_of_example(name, places) {
            read = read.at(Some(place));
        }
        let mut failed = self.failed.iter_mut();
        let same = failed.find(|test| test.name == name && test.cause == Cause::default());
        match same {
            Some(test) => test.cause = read,
            None => self.failed.push(FailedTest {
                name: name.to_owned(),
                cause: read,
            }),
        }
    }
}

/// The name in `---- <name> stdout ----`.
fn section(line: &str) -> Option<&str> {
    let name = line.strip_prefix("---- ")?.strip_suffix(" ----")?;
    name.strip_suffix(" stdout")
        .or_else(|| name.strip_suffix(" stderr"))
}

/// The number in `running 3 tests`.
fn started(line: &str) -> Option<u64> {
    let (count, word) = line.strip_prefix("running ")?.split_once(' ')?;
    matches!(word, "test" | "tests").then_some(())?;
    count.parse().ok()
}

/// The place in the name of a doc example, such as `src/lib.rs - add (line 3)`. Its panic is in a
/// file that is gone.
fn place_of_example(name: &str, places: &Places<'_>) -> Option<(std::path::PathBuf, u32)> {
    let (path, rest) = name.split_once(" - ")?;
    let (_, line) = rest.rsplit_once("(line ")?;
    let line = line.strip_suffix(')')?.parse().ok()?;
    Some((places.find(path), line))
}

/// Reads the runs of `cargo test`.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let mut run = Run::default();
    let free = lines.free();
    for (index, (at, line)) in free.iter().enumerate() {
        let next = free.get(index + 1).map_or("", |(_, next)| *next);
        if run.read((line, next), places) {
            lines.take(*at);
        }
    }
    run.close(places);
    if run.total == 0 {
        return;
    }
    let rest = lines.free();
    let ended = ended_by_signal(&rest, &mut run);
    seen.failed.splice(0..0, ended);
    seen.failed.append(&mut run.failed);
    seen.add_total(run.total);
    seen.passed += run.passed;
    for name in &run.slow {
        seen.slow.push((*name).to_owned());
        seen.add_open((*name).to_owned());
    }
    for name in run.lost_name.into_iter().chain(run.pending) {
        seen.add_open(name.to_owned());
    }
}

/// The test that ended its program with a signal. Tests run beside each other, so the output does
/// not always name it.
fn ended_by_signal(rest: &[(usize, &str)], run: &mut Run<'_>) -> Option<FailedTest> {
    let number = rest.iter().find_map(|(_, line)| signal::in_text(line))?;
    let thread = rest.iter().find_map(|(_, line)| {
        let (name, said) = line.strip_prefix("thread '")?.split_once('\'')?;
        let is_overflow = said.contains("has overflowed its stack");
        (is_overflow || said.contains("panicked at ")).then_some((name, is_overflow))
    });
    let is_overflow = thread.is_some_and(|(_, is_overflow)| is_overflow);
    let named = thread.map(|(name, _)| name);
    // With one thread the tests run in `main`.
    let named = named.filter(|name| *name != "main" && !name.starts_with('<'));
    let what = format!(
        "{}{} stopped its test program",
        if is_overflow {
            "it overflowed its stack, and "
        } else {
            ""
        },
        signal::named(number)
    );
    if let Some(name) = run
        .lost_name
        .take()
        .or_else(|| run.pending.take())
        .or(named)
    {
        return Some(FailedTest {
            name: name.to_owned(),
            cause: Cause::new(&what),
        });
    }
    let left = run.lost.saturating_add(run.left);
    let left = crate::message::count(usize::try_from(left).unwrap_or(usize::MAX), "test");
    let reason = format!(
        "{} stopped a test program before {left} had a result; with RUST_TEST_THREADS=1 the \
         output names the test",
        signal::named(number)
    );
    Some(FailedTest {
        name: String::new(),
        cause: Cause::new(&reason),
    })
}

/// Why a test in Rust failed, from what it printed.
pub(super) fn cause(text: &[&str], places: &Places<'_>) -> Option<Cause> {
    const NO_PANIC: &str = "note: test did not panic as expected at ";
    const WRONG: &str = "panic did not contain expected string";
    let text: Vec<&str> = text.iter().map(|line| line.trim_end()).collect();
    let after = |words: &str| {
        let mut rest = text.iter().filter_map(|line| line.split_once(words));
        rest.next().map(|(_, rest)| rest)
    };
    if let Some(place) = after(NO_PANIC) {
        let cause = Cause::new("it did not panic, but it should");
        return Some(cause.at(place_of(place, places)));
    }
    let Some(at) = text.iter().position(|line| line.contains("panicked at ")) else {
        let error = text.iter().find(|line| line.trim().starts_with("Error: "));
        return error.map(|line| Cause::new(line));
    };
    let place = after("panicked at ").and_then(|place| place_of(place, places));
    let is_end = |line: &&&str| {
        let line = line.trim_start();
        line.starts_with("note: ") || line.starts_with("stack backtrace:")
    };
    let said: Vec<&str> = text[at + 1..]
        .iter()
        .take_while(|line| !is_end(line))
        .copied()
        .collect();
    let mut reason = sides(&said).unwrap_or_else(|| {
        let mut said = said.iter().map(|line| line.trim());
        let said: Vec<&str> = said.by_ref().filter(|line| !line.is_empty()).collect();
        said.join("; ")
    });
    if text.iter().any(|line| line.contains(WRONG))
        && let Some(wanted) = after("expected substring: ")
    {
        reason = format!("it panicked with \"{reason}\", but should say {wanted}");
    }
    Some(Cause::new(&reason).at(place))
}

/// A failed comparison with its two values, such as ``assertion `left == right` failed (left: 1,
/// right: 2)``.
fn sides(said: &[&str]) -> Option<String> {
    let first = said.first()?.trim();
    first.starts_with("assertion ").then_some(())?;
    let at = |word: &str| said.iter().position(|line| line.trim().starts_with(word));
    let (left, right) = (at("left: ")?, at("right: ")?);
    let value = |line: &str| line.split_once(": ").map(|(_, value)| value.to_owned());
    let (left_value, right_value) = values(&value(said[left])?, &value(said[right])?);
    let words = said[..left].iter().map(|line| line.trim());
    let words: Vec<&str> = words.filter(|line| !line.is_empty()).collect();
    let words = super::cause::cut(&words.join("; "), 150);
    // The values stand first: a long text of the author must not hide them.
    let (head, own) = words.split_once(" failed: ").unwrap_or((&words, ""));
    let head = head.strip_suffix(" failed").unwrap_or(head);
    let own = if own.is_empty() {
        String::new()
    } else {
        format!(": {own}")
    };
    Some(format!(
        "{head} failed (left: {left_value}, right: {right_value}){own}"
    ))
}

/// The file and the line in `src/lib.rs:10:25:`. A drive letter has a colon too.
fn place_of(text: &str, places: &Places<'_>) -> Option<(std::path::PathBuf, u32)> {
    let text = text.trim().trim_end_matches(':');
    let mut parts = text.rsplitn(3, ':');
    let column: u32 = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let path = parts.next().filter(|path| !path.is_empty())?;
    (column > 0 && line > 0).then(|| (places.find(path), line))
}
