//! The output of `node --test`: its own form, and TAP, which older versions print into a pipe.

use super::lines::Lines;
use super::places::Places;
use super::{Cause, FailedTest, TestsSeen, cause::values};

/// The title above the reasons.
const REASONS: &str = "✖ failing tests:";

/// What a file has as its reason when it could not be loaded. Its real error stands before its name.
const NO_REASON: &str = "test failed";

/// The name in `✖ adds (0.66ms)`, which other runners write without the brackets or the dot.
fn marked<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let (name, time) = line.trim_start().strip_prefix(mark)?.rsplit_once(" (")?;
    let time = time.trim_end().strip_suffix("ms)")?;
    let is_time = time.contains('.') && time.parse::<f64>().is_ok();
    is_time.then_some(name)
}

/// The name in `not ok 3 - adds`. A test that is still to do does not fail the run.
fn not_ok(line: &str) -> Option<&str> {
    let (number, name) = line
        .trim_start()
        .strip_prefix("not ok ")?
        .split_once(" - ")?;
    let is_number = number.parse::<u64>().is_ok();
    (is_number && !name.contains(" # TODO") && !name.contains(" # SKIP")).then_some(name)
}

/// Reads the runs of `node --test`.
pub(super) fn read(lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    let free = lines.free();
    let before = seen.failed.len();
    tap(&free, lines, places, seen);
    if seen.failed.len() == before {
        own_form(&free, lines, places, seen);
    }
    let is_known =
        seen.failed.len() > before || free.iter().any(|(_, line)| marked(line, "✔ ").is_some());
    if !is_known {
        return;
    }
    for (at, line) in &free {
        let count = |word: &str| {
            let rest = line
                .strip_prefix("ℹ ")
                .or_else(|| line.strip_prefix("# "))?;
            rest.strip_prefix(word)?.trim().parse::<u64>().ok()
        };
        let passed = count("pass ");
        if let Some(number) = passed
            .or_else(|| count("fail "))
            .or_else(|| count("cancelled "))
        {
            seen.add_total(number);
            seen.passed += passed.unwrap_or(0);
            lines.take(*at);
        }
    }
}

/// The failed tests of the own form. A run that was stopped has only their names.
fn own_form(
    free: &[(usize, &str)],
    lines: &mut Lines<'_>,
    places: &Places<'_>,
    seen: &mut TestsSeen,
) {
    let start = free.iter().position(|(_, line)| *line == REASONS);
    let (names, reasons) = free.split_at(start.unwrap_or(free.len()));
    let is_group = |name: &str| {
        let mut titles = names.iter().map(|(_, line)| line.trim_start());
        titles.any(|line| line.strip_prefix("▶ ") == Some(name))
    };
    for (at, line) in names {
        let Some(name) = marked(line, "✖ ") else {
            continue;
        };
        lines.take(*at);
        if start.is_none() && !is_group(name) {
            seen.failed.push(FailedTest {
                name: name.to_owned(),
                cause: Cause::default(),
            });
        }
    }
    let mut rows = reasons.iter().peekable();
    while let Some((above, title)) = rows.next() {
        lines.take(*above);
        // `test at a.test.js:3:1` stands above the name.
        let Some(place) = title.strip_prefix("test at ").and_then(place) else {
            continue;
        };
        let Some(name) = rows.peek().and_then(|(_, line)| marked(line, "✖ ")) else {
            continue;
        };
        let mut text = Vec::new();
        while let Some((at, line)) = rows.next_if(|(_, own)| !own.starts_with("test at ")) {
            lines.take(*at);
            text.push(*line);
        }
        let text = &text[1..];
        let error = text.iter().map(|own| own.trim());
        let error: Vec<&str> = error.take_while(|own| !own.starts_with("at ")).collect();
        let reason = reason(&error).trim_matches('\'').to_owned();
        push((name, &reason), (place, text), (names, places), seen);
    }
}

/// The failed tests of TAP. Below each stand its facts, from `---` to `...`.
fn tap(free: &[(usize, &str)], lines: &mut Lines<'_>, places: &Places<'_>, seen: &mut TestsSeen) {
    for (start, (at, line)) in free.iter().enumerate() {
        let Some(name) = not_ok(line) else { continue };
        let facts = free[start + 1..].iter();
        let facts: Vec<(usize, &str)> = facts
            .take_while(|(_, own)| own.trim() != "...")
            .copied()
            .collect();
        let text: Vec<&str> = facts.iter().map(|(_, own)| *own).collect();
        let fact = |key: &str| fact(&text, key);
        // Other programs that print TAP do not say this.
        let Some(kind) = fact("failureType: ") else {
            continue;
        };
        lines.take(*at);
        for (own, _) in &facts {
            lines.take(*own);
        }
        let Some(place) = fact("location: ").and_then(place) else {
            continue;
        };
        if kind == "subtestsFailed" {
            continue;
        }
        let reason = match fact("error: ") {
            Some("|-") => {
                let error = text.iter().map(|own| own.trim());
                let error = error.skip_while(|own| *own != "error: |-").skip(1);
                let is_end = |own: &&str| own.starts_with("code: '") || own.starts_with("stack:");
                reason(&error.take_while(|own| !is_end(own)).collect::<Vec<_>>())
            }
            Some(said) => said.to_owned(),
            None => String::new(),
        };
        let class = fact("name: ").filter(|class| *class != "AssertionError");
        let reason = class.map_or_else(|| reason.clone(), |class| format!("{class}: {reason}"));
        push(
            (name, &reason),
            (place, &text),
            (&free[..start], places),
            seen,
        );
    }
}

/// The value of `key` in the facts of TAP.
fn fact<'a>(text: &[&'a str], key: &str) -> Option<&'a str> {
    let mut found = text
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix(key));
    found.next().map(|value| value.trim().trim_matches('\''))
}

/// Adds a failed test. It is placed where its own file fails, else where it starts.
fn push(
    (name, reason): (&str, &str),
    ((path, line), text): ((&str, u32), &[&str]),
    (before, places): (&[(usize, &str)], &Places<'_>),
    seen: &mut TestsSeen,
) {
    let is_own = |(own, _): &(&str, u32)| *own == path || own.ends_with(&format!("/{path}"));
    let place = text.iter().filter_map(|own| frame(own)).find(is_own);
    let (path, line) = place.unwrap_or((path, line));
    let is_silent = reason == NO_REASON;
    let error = is_silent.then(|| error_of_file(name, before)).flatten();
    seen.failed.push(FailedTest {
        name: name.to_owned(),
        cause: Cause::new(error.as_deref().unwrap_or(reason)).at(Some((places.find(path), line))),
    });
}

/// The error that `file` printed: it stands between the name of the test before it and its own.
fn error_of_file(file: &str, before: &[(usize, &str)]) -> Option<String> {
    let title = |line: &str| line.strip_prefix("# Subtest: ").map(str::to_owned);
    let name = |line: &str| {
        let mark = marked(line, "✖ ").or_else(|| marked(line, "✔ "));
        mark.map(str::to_owned).or_else(|| title(line))
    };
    let end = before
        .iter()
        .position(|(_, line)| name(line).as_deref() == Some(file))?;
    let own = before[..end].iter().rev().map(|(_, line)| *line);
    let mut own = own.take_while(|line| name(line).is_none());
    own.find_map(|line| {
        let said = line.trim_start_matches("# ");
        is_error(said).then(|| without_code(said))
    })
}

/// True for a line such as `TypeError: no such user` or `Error [ERR_X]: no module`.
fn is_error(line: &str) -> bool {
    let class = line.split([':', ' ']).next().unwrap_or_default();
    let is_class = class.ends_with("Error") && class.chars().all(char::is_alphanumeric);
    is_class && line.contains(": ")
}

/// `TypeError [ERR_X]: why` without the code. An assertion is known by its words.
fn without_code(line: &str) -> String {
    let Some((class, why)) = line.split_once(": ").filter(|_| is_error(line)) else {
        return line.to_owned();
    };
    match class.split(' ').next() {
        Some("AssertionError") | None => why.to_owned(),
        Some(class) => format!("{class}: {why}"),
    }
}

/// The reason in the lines of an error: the first, and the two values when it ends with a colon.
fn reason(error: &[&str]) -> String {
    let mut said = error.iter().filter(|line| !line.is_empty());
    let first = without_code(said.next().copied().unwrap_or_default());
    if !first.ends_with(':') {
        return first;
    }
    let Some(next) = said.next().filter(|line| **line != "+ actual - expected") else {
        let side = |mark: char| said.clone().find_map(|line| line.strip_prefix(mark));
        let (Some(actual), Some(expected)) = (side('+'), side('-')) else {
            return first.trim_end_matches(':').to_owned();
        };
        let (actual, expected) = values(actual.trim(), expected.trim());
        let first = first.trim_end_matches(':');
        return format!("{first} (actual: {actual}, expected: {expected})");
    };
    format!("{first} {next}")
}

/// The file and the line in `test/a.test.js:3:1`.
fn place(text: &str) -> Option<(&str, u32)> {
    let mut parts = text.trim().rsplitn(3, ':');
    parts.next()?.parse::<u32>().ok()?;
    let line = parts.next()?.parse().ok()?;
    Some((parts.next()?, line))
}

/// The same in a frame such as `at f (file:///a/b.js:3:1)`.
fn frame(line: &str) -> Option<(&str, u32)> {
    let (_, rest) = line.split_once("file://")?;
    place(rest.trim_end_matches([')', '{', ' ']))
}
