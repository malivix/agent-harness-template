//! The output of `go test`, with and without `-v`.

use std::collections::BTreeMap;

use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen, cause::cut};

/// What the time limit of `go test` itself says.
const TIMED_OUT: &str = "panic: test timed out after ";

/// A file and a line, as a log line names them.
type Place<'a> = (&'a str, u32);

/// The tests of one package.
#[derive(Default)]
struct Package<'a> {
    /// The tests that `-v` named, in order, and whether they have a result.
    started: Vec<(&'a str, bool)>,
    failed: Vec<&'a str>,
    /// What each test said.
    said: BTreeMap<&'a str, Vec<&'a str>>,
    /// The test that the next lines belong to.
    now: Option<&'a str>,
    /// A panic ended the package. What follows is its trace.
    panic: Option<Vec<&'a str>>,
    /// The tests that ran at the time limit of `go test`, and that limit.
    late: Option<(&'a str, Vec<&'a str>)>,
    ran: u64,
    passed: u64,
}

/// The test in `=== RUN   TestAdd`.
fn started(line: &str) -> Option<(&str, &str)> {
    let (word, name) = line.strip_prefix("=== ")?.split_once(' ')?;
    let is_word = matches!(word, "RUN" | "CONT" | "NAME" | "PAUSE");
    is_word.then_some((word, name.trim()))
}

/// The result and the test in `--- FAIL: TestAdd (0.00s)`.
fn ended(line: &str) -> Option<(&str, &str)> {
    let (word, rest) = line.trim_start().strip_prefix("--- ")?.split_once(": ")?;
    let (name, time) = rest.rsplit_once(" (")?;
    let is_result = matches!(word, "PASS" | "FAIL" | "SKIP") && time.ends_with("s)");
    is_result.then_some((word, name))
}

/// The package in a line such as `FAIL example.com/demo 0.1s`, and what follows it.
fn package(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("FAIL\t");
    let rest = rest.or_else(|| line.strip_prefix("ok  \t"))?;
    let end = rest.find(['\t', ' ']).unwrap_or(rest.len());
    Some((&rest[..end], rest[end..].trim()))
}

impl<'a> Package<'a> {
    /// Reads `line` and says whether it belongs to a test.
    fn read(&mut self, line: &'a str) -> bool {
        if let Some(limit) = line.strip_prefix(TIMED_OUT) {
            self.late = Some((limit, Vec::new()));
            self.panic = Some(Vec::new());
            return true;
        }
        if let Some(trace) = &mut self.panic {
            if let Some((_, late)) = &mut self.late
                && let Some((name, _)) =
                    line.strip_prefix("\t\t").and_then(|it| it.split_once(" ("))
            {
                late.push(name);
            }
            trace.push(line);
            return true;
        }
        if let Some((word, name)) = started(line) {
            self.now = Some(name);
            if word == "RUN" {
                self.started.push((name, false));
            }
            return true;
        }
        if let Some((word, name)) = ended(line) {
            for (own, has_ended) in &mut self.started {
                *has_ended |= *own == name;
            }
            self.ran += 1;
            self.passed += u64::from(word == "PASS");
            if word == "FAIL" {
                self.failed.push(name);
            }
            self.now = Some(name);
            return true;
        }
        if line.starts_with("panic: ") {
            self.panic = Some(vec![line]);
            return true;
        }
        let Some(name) = self.now else {
            return false;
        };
        let is_said = line.starts_with("    ");
        if is_said {
            self.said.entry(name).or_default().push(line);
        }
        is_said
    }

    /// The tests of `-v` without a result. One that waits for its own parts is left out.
    fn open(&self) -> Vec<&'a str> {
        let open = self.started.iter().filter(|(_, has_ended)| !has_ended);
        let open: Vec<&str> = open.map(|(name, _)| *name).collect();
        let has_part = |name: &str| open.iter().any(|own| is_part(own, name));
        open.iter()
            .copied()
            .filter(|name| !has_part(name))
            .collect()
    }

    /// The tests that ended, and those that still ran.
    fn count(&self) -> u64 {
        let open = if self.panic.is_none() {
            self.open().len()
        } else {
            0
        };
        self.ran.saturating_add(u64::try_from(open).unwrap_or(0))
    }

    /// The failed tests. One that failed only through its parts is left out.
    fn failures(&self, places: &Places<'_>, package: &str) -> Vec<FailedTest> {
        let said = |name: &str| self.said.get(name);
        let has_part = |name: &str| self.failed.iter().any(|own| is_part(own, name));
        let own = self
            .failed
            .iter()
            .filter(|name| said(name).is_some() || !has_part(name));
        let test = |name: &&str| {
            let read = said(name).and_then(|text| cause(text, places, package));
            FailedTest {
                name: (*name).to_owned(),
                cause: read.unwrap_or_default(),
            }
        };
        let mut failed: Vec<FailedTest> = own.map(test).collect();
        if let Some(trace) = self.panic.as_ref().filter(|_| self.late.is_none()) {
            let (name, cause) = self.panicked(trace, places);
            let same = failed.iter_mut().find(|its| its.name == name);
            match same {
                Some(same) => same.cause = cause,
                None => failed.push(FailedTest { name, cause }),
            }
        }
        failed
    }

    /// The test that a panic ended, and why.
    fn panicked(&self, trace: &[&str], places: &Places<'_>) -> (String, Cause) {
        // `example.com/demo.TestNil(0x32)`, then a line with its place.
        let is_test = |line: &&&str| {
            let name = line.rsplit_once('.').map(|(_, name)| name);
            !line.starts_with('\t') && name.is_some_and(|name| name.starts_with("Test"))
        };
        let of_trace = trace.iter().find(is_test).and_then(|line| {
            let name = line.rsplit_once('.')?.1;
            Some(name.split(['(', '.']).next().unwrap_or(name))
        });
        let name = self.failed.last().copied().or(of_trace);
        let name = name.or_else(|| self.open().last().copied());
        let place = trace.iter().find_map(|line| {
            let (path, rest) = line.strip_prefix('\t')?.split_once("_test.go:")?;
            let number = rest.split(' ').next()?.parse().ok()?;
            Some((places.find(&format!("{path}_test.go")), number))
        });
        let first = trace.first().copied().unwrap_or_default();
        let first = first.split(" [recovered").next().unwrap_or(first);
        let signal = trace.iter().find_map(|line| {
            let (signal, _) = line.strip_prefix("[signal ")?.split_once(':')?;
            Some(format!(" (signal {signal})"))
        });
        let reason = format!("{}{}", cut(first, 200), signal.unwrap_or_default());
        let name = name.unwrap_or_default().to_owned();
        (name, Cause::new(&reason).at(place))
    }
}

/// True when `own` is a subtest of `name`.
fn is_part(own: &str, name: &str) -> bool {
    own.strip_prefix(name)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Reads the runs of `go test`.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let mut now = Package::default();
    let (mut ran, mut is_verbose) = (0, false);
    let mut unbuilt = Vec::new();
    for (at, line) in lines.free() {
        if let Some((name, rest)) = package(line) {
            lines.take(at);
            if rest.starts_with("[build failed]") || rest.starts_with("[setup failed]") {
                unbuilt.push(name);
                continue;
            }
            is_verbose |= !now.started.is_empty();
            ran += now.count();
            close(&std::mem::take(&mut now), name, places, seen);
        } else if now.read(line) {
            lines.take(at);
        }
    }
    is_verbose |= !now.started.is_empty();
    ran += now.count();
    close(&now, "", places, seen);
    if is_verbose {
        seen.add_total(ran);
    }
    for name in unbuilt {
        seen.failed.push(not_built(name, lines, places));
    }
}

fn close(package: &Package<'_>, full_name: &str, places: &Places<'_>, seen: &mut TestsSeen) {
    seen.passed += package.passed;
    seen.failed.extend(package.failures(places, full_name));
    if let Some((limit, late)) = &package.late {
        let has_part = |name: &str| late.iter().any(|own| is_part(own, name));
        let late: Vec<&&str> = late.iter().filter(|name| !has_part(name)).collect();
        for (at, name) in late.into_iter().enumerate() {
            let reason = format!("it had not ended at the limit of {limit} of `go test`");
            let cause = Cause::new(&reason);
            let test = FailedTest {
                name: (*name).to_owned(),
                cause,
            };
            seen.failed.splice(at..at, [test]);
        }
    } else if package.panic.is_none() {
        for name in package.open() {
            seen.add_open(name.to_owned());
        }
    }
}

/// The fault of a package that does not build, with the first error of the compiler.
fn not_built(name: &str, lines: &Lines<'_>, places: &Places<'_>) -> FailedTest {
    let free = lines.free();
    let head = format!("# {name}");
    let mut own = free.iter().map(|(_, line)| *line);
    let _head = own.find(|line| line.split(" [").next() == Some(&head));
    let error = own.find_map(|line| {
        let mut parts = line.trim_start_matches("vet: ").splitn(4, ':');
        let path = parts.next().filter(|path| {
            std::path::Path::new(path)
                .extension()
                .is_some_and(|it| it == "go")
        })?;
        let number = parts.next()?.parse().ok()?;
        let (_, words) = (parts.next()?, parts.next()?);
        Some((places.find(path), number, words.trim()))
    });
    let words = error.as_ref().map(|(_, _, words)| format!(": {words}"));
    let reason = format!("package {name} does not build{}", words.unwrap_or_default());
    FailedTest {
        name: String::new(),
        cause: Cause::new(&reason).at(error.map(|(path, line, _)| (path, line))),
    }
}

/// Why a test failed, from what it logged, such as `    calc_test.go:7: got 3, want 4`. The first
/// error stands first; a log line before it can have any words.
pub(super) fn cause(text: &[&str], places: &Places<'_>, package: &str) -> Option<Cause> {
    if let Some(at) = text.iter().position(|line| line.starts_with("panic: ")) {
        return Some(Package::default().panicked(&text[at..], places).1);
    }
    // The place, and the words with their further lines.
    let mut logs: Vec<(Place<'_>, Vec<&str>)> = Vec::new();
    for line in text {
        let said = line.trim();
        if started(line).is_some() || ended(line).is_some() || said.is_empty() {
            continue;
        }
        let place = said.split_once(".go:").and_then(|(path, rest)| {
            let (number, words) = rest.split_once(':')?;
            let end = path.len() + ".go".len();
            let is_path = !path.contains(char::is_whitespace);
            let number = number.parse().ok().filter(|_| is_path)?;
            Some(((&said[..end], number), words.trim()))
        });
        match (place, logs.last_mut()) {
            (Some((place, words)), _) => logs.push((place, vec![words])),
            (None, Some((_, words))) => words.push(said),
            (None, None) => {}
        }
    }
    let ((path, line), _) = logs.first()?;
    let place = (places.in_package(path, package), *line);
    let said = logs.iter().map(|(_, words)| words.join("; "));
    let said: Vec<String> = said.filter(|words| !words.is_empty()).collect();
    Some(Cause::new(&said.join("; ")).at(Some(place)))
}
