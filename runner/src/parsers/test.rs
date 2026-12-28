//! The `test` step parser, for `cargo nextest run --profile default --retries 0`.
//!
//! nextest's stability policy keeps its human output and everything on stderr out of its
//! public API, and its libtest JSON output is experimental. `JUnit` XML is the documented
//! machine-readable output of a test run on both 0.9.92 and the pinned 0.9.152, so this parser
//! reads the report that `.config/nextest.toml` asks for, at
//! `<root>/target/nextest/default/junit.xml` ([nextest `JUnit` support]). That place does not
//! move with `CARGO_TARGET_DIR`; a 0.9.92 run with the variable set wrote it there.
//!
//! With `{nextest-junit}`, read only the report under the invocation's private store.
//! A run that fails before the tests start, such as on a compile error, writes no report, but
//! an earlier run's report stays. So a report is read only when the program of this step wrote it
//! ([`super::OldReport`]). A killed run can leave a nextest behind that still writes. So the root
//! `timestamp`, the start of the test run, must not be before the start of the step either.
//!
//! The root total must match the cases that ran. Each case needs a distinct binary and
//! test name pair. A missing, old, incomplete or inconsistent report gives `examined = 0`.
//! A count mismatch keeps findings from the individual cases.
//! A test that passed only on a retry is a finding, because QM-38 allows no retry.
//!
//! nextest exits with 4, `NO_TESTS_RUN` in nextest-metadata, when `--no-tests=fail` finds no
//! test. Its finding asks for a test in the changed crate. When only the changed crates have none,
//! `verify` makes a note of it (`no-test-in-a-part`).
//!
//! [nextest `JUnit` support]: https://nexte.st/docs/machine-readable/junit/

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::parsers::{evidence, exit_finding, new_report, unread_note};
use crate::record::Finding;

/// The measure of a failing test.
const QM: &str = "QM-38";

/// The fix line of a failing test.
const FIX: &str = super::generic::TEST_FIX;

/// The fix line of a run that found no test.
const NO_TEST_FIX: &str = "add a test to the changed crate";

/// nextest's exit code when no test ran.
pub(super) const NO_TESTS_RUN: i32 = 4;

/// A regular failure takes precedence over a retry marker in the same case.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureKind {
    Regular,
    Retry,
}

/// The report of the `default` profile, under the root. nextest keeps its store at
/// `target/nextest` under the workspace root, even when `CARGO_TARGET_DIR` moves the build.
pub(crate) const REPORT: &str = "target/nextest/default/junit.xml";

/// What to check when nextest exits successfully without usable results.
pub(super) const REPORT_FIX: &str = "check `target/nextest/default/junit.xml` for a fresh report with matching totals and distinct test names per binary";

/// Reads the `JUnit` report of the selected nextest profile.
///
/// # Errors
///
/// Returns the errors of [`crate::own_paths::check_link`]. A report that cannot be read gives
/// `examined = 0`.
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let path = match (&context.spec.nextest, context.spec.report.as_deref()) {
        (None, None) => REPORT,
        (Some(_), Some(bound)) if Path::new(bound).is_absolute() => bound,
        _ => return missing(output, context),
    };
    let parsed = new_report(context, path)?.and_then(|text| read_report(&text, context));
    let Some(mut parsed) = parsed else {
        return missing(output, context);
    };
    let extra = exit_finding(output, &parsed.findings, QM, exit_fix(output));
    parsed.findings.extend(extra);
    Ok(parsed)
}

fn exit_fix(output: &ProgramOutput) -> &'static str {
    if output.status == Some(NO_TESTS_RUN) {
        NO_TEST_FIX
    } else {
        FIX
    }
}

/// Keep the process diagnostic even when there is no usable report.
#[expect(clippy::unnecessary_wraps, reason = "a ParserFn returns a Result")]
pub(crate) fn missing(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    let report = context.spec.report.as_deref();
    let seen = evidence::findings(output, context, QM).map(|(parsed, _)| parsed.findings);
    let exit = || {
        exit_finding(output, &[], QM, exit_fix(output))
            .into_iter()
            .collect()
    };
    Ok(CheckOutput {
        findings: seen.unwrap_or_else(exit),
        note: unread_note(output, context, report.or(Some(REPORT))),
        ..CheckOutput::default()
    })
}

/// The first element and the text after its start tag.
pub(crate) fn report_root(mut text: &str) -> Option<(&str, &str)> {
    let mut tag = next_tag(&mut text)?;
    if tag.starts_with("!DOCTYPE ") {
        tag = next_tag(&mut text)?;
    }
    Some((tag, text))
}

/// Read one tag without its brackets. Skip examples in comments and CDATA.
/// Return `None` at EOF or if a tag is incomplete.
fn next_tag<'a>(rest: &mut &'a str) -> Option<&'a str> {
    while let Some((_, start)) = rest.split_once('<') {
        let skip = if start.starts_with("![CDATA[") {
            Some("]]>")
        } else if start.starts_with("!--") {
            Some("-->")
        } else if start.starts_with('?') {
            Some("?>")
        } else {
            None
        };
        if let Some(end) = skip {
            *rest = start.split_once(end)?.1;
            continue;
        }
        let index = tag_end(start)?;
        *rest = &start[index + 1..];
        return Some(&start[..index]);
    }
    None
}

/// An attribute can contain a literal greater-than sign.
fn tag_end(start: &str) -> Option<usize> {
    let mut quote = None;
    for (index, byte) in start.bytes().enumerate() {
        match quote {
            Some(open) if open == byte => quote = None,
            None if matches!(byte, b'\'' | b'"') => quote = Some(byte),
            None if byte == b'>' => return Some(index),
            _ => {}
        }
    }
    None
}

fn element_name(tag: &str) -> Option<&str> {
    Some(tag.split_ascii_whitespace().next()?.trim_end_matches('/'))
}

/// A second report, even a partial one, makes the first result ambiguous.
fn end_of_report(mut rest: &str) -> Option<()> {
    loop {
        rest = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        if rest.is_empty() {
            return Some(());
        }
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->")?.1;
        } else {
            let (instruction, tail) = rest.strip_prefix("<?")?.split_once("?>")?;
            let target = instruction.split_ascii_whitespace().next()?;
            if target.eq_ignore_ascii_case("xml") {
                return None;
            }
            rest = tail;
        }
    }
}

pub(crate) struct TestCase<'a> {
    pub(crate) tag: &'a str,
    pub(crate) failure: Option<(FailureKind, &'a str)>,
    /// The start tag of that failure.
    failure_tag: &'a str,
    stdout: &'a str,
    stderr: &'a str,
}

impl TestCase<'_> {
    /// The message of the failure.
    pub(crate) fn said(&self) -> String {
        attribute(self.failure_tag, "message").unwrap_or_default()
    }

    /// The text of the failure. When a panic had the wrong words, only the test harness of Rust
    /// knows it, and nextest leaves its note in the output.
    pub(crate) fn words(&self) -> String {
        let Some((_, text)) = self.failure else {
            return String::new();
        };
        let text = diagnostic_text(text);
        if self
            .stdout
            .contains("panic did not contain expected string")
        {
            return format!("{text}\n{}", diagnostic_text(self.stdout));
        }
        text
    }
}

/// Keep the start of the selected diagnostic. A regular failure takes precedence over retries.
impl<'a> TestCase<'a> {
    fn observe(&mut self, name: &str, tag: &'a str, rest: &'a str) {
        let text = if tag.ends_with('/') { "" } else { rest };
        match name {
            "failure" | "error" => {
                self.failure = Some((FailureKind::Regular, text));
                self.failure_tag = tag;
            }
            "flakyFailure" | "flakyError" | "rerunFailure" | "rerunError" => {
                if self.failure.is_none() {
                    self.failure = Some((FailureKind::Retry, text));
                    self.failure_tag = tag;
                }
            }
            "system-err" => self.stderr = text,
            "system-out" => self.stdout = text,
            _ => {}
        }
    }
}

/// Read the first text segment only. CDATA already contains the literal text.
fn diagnostic_text(rest: &str) -> String {
    let text = rest.trim_start();
    if let Some(data) = text.strip_prefix("<![CDATA[") {
        return data
            .split_once("]]>")
            .map_or_else(String::new, |(literal, _)| literal.to_owned());
    }
    unescape(text.split_once('<').map_or("", |(plain, _)| plain))
}

/// Read direct children only. A skip cannot erase a failed attempt.
fn read_case<'a>(tag: &'a str, rest: &mut &'a str, cases: &mut Vec<TestCase<'a>>) -> Option<()> {
    let mut case = TestCase {
        tag,
        failure: None,
        failure_tag: "",
        stdout: "",
        stderr: "",
    };
    // GoogleTest lists a disabled test this way.
    let mut is_skipped = attribute(tag, "status").as_deref() == Some("notrun");
    if tag.ends_with('/') {
        if !is_skipped {
            cases.push(case);
        }
        return Some(());
    }
    let mut depth = 0_usize;
    loop {
        let child = next_tag(rest)?;
        let name = element_name(child)?;
        if name == "/testcase" {
            (depth == 0).then_some(())?;
            break;
        }
        if name.starts_with('/') {
            depth = depth.checked_sub(1)?;
            continue;
        }
        if depth == 0 {
            case.observe(name, child, rest);
            is_skipped |= name == "skipped";
        }
        depth += usize::from(!child.ends_with('/'));
    }
    if case.failure.is_some() || !is_skipped {
        cases.push(case);
    }
    Some(())
}

/// A suite may omit failure and error counts. Each supplied count must be zero for a pass.
fn allows_clean_result(tag: &str) -> bool {
    fields(tag, ["failures", "errors"]).is_some_and(|counts| {
        counts
            .into_iter()
            .flatten()
            .all(|value| decoded_field(value).is_some_and(|count| count.parse::<u64>() == Ok(0)))
    })
}

/// Each case that ran, with at most one finding per case. Check all suite
/// summaries before accepting a pass. Keep failed attempts even on a mismatch.
pub(crate) fn test_cases<'a>(root: &str, mut rest: &'a str) -> Option<Vec<TestCase<'a>>> {
    let suite = element_name(root)?;
    let close = match suite {
        "testsuites" => "/testsuites",
        "testsuite" => "/testsuite",
        _ => return None,
    };
    let mut suites = usize::from(!root.ends_with('/'));
    let mut can_pass = allows_clean_result(root);
    let mut cases = Vec::new();
    while suites > 0 {
        let tag = next_tag(&mut rest)?;
        let element = element_name(tag)?;
        if matches!(element, "testsuite" | "testsuites") {
            can_pass &= allows_clean_result(tag);
        }
        // A case reads its own children, so this one belongs to a suite.
        can_pass &= !matches!(element, "failure" | "error");
        if element == close {
            suites -= 1;
        } else if element == suite && !tag.ends_with('/') {
            suites += 1;
        } else if element == "testcase" {
            read_case(tag, &mut rest, &mut cases)?;
        }
    }
    end_of_report(rest)?;
    (can_pass || cases.iter().any(|case| case.failure.is_some())).then_some(cases)
}

/// True when a suite says that it had more tests than it lists, or says it in no number. A package
/// without tests says 0 or nothing.
pub(crate) fn lacks_cases(mut text: &str) -> bool {
    let mut count = 0_u64;
    // What each open suite says, and the cases before it.
    let mut open = Vec::new();
    while let Some(tag) = next_tag(&mut text) {
        let element = element_name(tag).unwrap_or_default();
        let is_suite = matches!(element, "testsuite" | "testsuites");
        if is_suite {
            let Ok(said) = attribute(tag, "tests").map_or(Ok(0), |tests| tests.parse::<u64>())
            else {
                return true;
            };
            open.push((said, count));
        }
        count += u64::from(element == "testcase");
        let is_end = element.starts_with("/testsuite") || (is_suite && tag.ends_with('/'));
        let suite = if is_end { open.pop() } else { None };
        if suite.is_some_and(|(said, before)| count - before < said) {
            return true;
        }
    }
    false
}

/// Read selected attributes on field boundaries. A repeated field is ambiguous.
fn fields<'a, const N: usize>(tag: &'a str, keys: [&str; N]) -> Option<[Option<&'a str>; N]> {
    let mut values = [None; N];
    let mut rest = tag.get(element_name(tag)?.len()..)?;
    loop {
        let next = rest.trim_ascii_start();
        if matches!(next, "" | "/") {
            return Some(values);
        }
        if next.len() == rest.len() {
            return None;
        }
        let (key, assignment) = next.split_once('=')?;
        let key = key.trim_ascii_end();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return None;
        }
        let quoted = assignment.trim_ascii_start();
        let quote = quoted.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        let (value, tail) = quoted[1..].split_once(quote)?;
        if let Some(index) = keys.iter().position(|&k| k == key)
            && values[index].replace(value).is_some()
        {
            return None;
        }
        rest = tail;
    }
}

/// Reject blank fields and control characters before using a name or counter.
fn invalid_field(value: &str) -> bool {
    value.trim().is_empty()
        || value.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

/// Decode once, so literal and escaped values compare equally.
fn decoded_field(value: &str) -> Option<Cow<'_, str>> {
    if value.contains('<') || invalid_field(value) {
        return None;
    }
    if !value.contains('&') {
        return Some(Cow::Borrowed(value));
    }
    let mut decoded = String::new();
    let mut rest = value;
    while let Some((before, reference)) = rest.split_once('&') {
        let (entity, after) = reference.split_once(';')?;
        decoded.push_str(before);
        decoded.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "apos" => '\'',
            "quot" => '"',
            _ => {
                let number = entity.strip_prefix('#')?;
                let (digits, radix) = number
                    .strip_prefix('x')
                    .map_or((number, 10), |hex| (hex, 16));
                // Rust accepts a leading plus. XML character references require digits.
                if digits.starts_with('+') {
                    return None;
                }
                let code = u32::from_str_radix(digits, radix).ok()?;
                char::from_u32(code)?
            }
        });
        rest = after;
    }
    decoded.push_str(rest);
    (!invalid_field(&decoded)).then_some(Cow::Owned(decoded))
}

/// Use the same binary and name in the count and the diagnostic.
fn case_identity(tag: &str) -> [Option<Cow<'_, str>>; 2] {
    fields(tag, ["classname", "name"])
        .unwrap_or_default()
        .map(|field| field.and_then(decoded_field))
}

/// A summary cannot establish a pass without matching case results.
fn verified_count(tag: &str, cases: &[TestCase<'_>]) -> Option<u64> {
    // Repeated root fields invalidate the count even when a case failed.
    let [total, _, _] = fields(tag, ["tests", "failures", "errors"])?;
    let total = total?.parse::<u64>().ok()?;
    if total != u64::try_from(cases.len()).ok()? {
        return None;
    }
    let mut seen = HashSet::with_capacity(cases.len());
    for case in cases {
        let [binary, name] = case_identity(case.tag);
        if !seen.insert((binary?, name?)) {
            return None;
        }
    }
    Some(total)
}

/// The count and findings of a whole report, or `None` for a cut, foreign or old one.
fn read_report(text: &str, context: &ParseContext<'_>) -> Option<CheckOutput> {
    let (tag, rest) = report_root(text)?;
    let [timestamp] = fields(tag, ["timestamp"])?;
    if element_name(tag)? != "testsuites" || is_before(timestamp?, context.started)? {
        return None;
    }
    let cases = test_cases(tag, rest)?;
    let examined = verified_count(tag, &cases).unwrap_or(0);
    let findings = cases
        .iter()
        .filter(|case| case.failure.is_some())
        .map(|case| failure(context, case))
        .collect();
    Some(CheckOutput {
        expected: None,
        unread: Vec::new(),
        examined,
        findings,
        skipped: None,
        note: None,
    })
}

/// The finding of one test case with a failed attempt, placed at its panic when the output names one.
fn failure(context: &ParseContext<'_>, case: &TestCase<'_>) -> Finding {
    let [binary, name] = case_identity(case.tag).map(Option::unwrap_or_default);
    let retried = matches!(case.failure, Some((FailureKind::Retry, _)));
    let words = case.words();
    let stderr = diagnostic_text(case.stderr);
    let mut cause = evidence::cause_in(context, &binary, (&case.said(), &words));
    if cause.line.is_none() {
        // The failure names the signal, and the output can name the place.
        let printed = evidence::cause_in(context, &binary, ("", &stderr));
        if printed.line.is_some() || cause.reason.is_empty() {
            let signal = words
                .trim_start()
                .starts_with("process aborted with signal");
            let reason = std::mem::take(&mut cause.reason);
            cause = printed;
            if signal {
                cause.reason = format!("{reason}: {}", cause.reason);
            }
        } else if stderr.contains("has overflowed its stack") {
            cause.reason.push_str(": it overflowed its stack");
        }
    }
    let mut message = format!("test {binary} {name} failed");
    if retried {
        message.push_str(" before or on a retry");
    }
    if !cause.reason.is_empty() {
        message = format!("{message}: {}", cause.reason);
    }
    Finding {
        qm: QM.to_owned(),
        path: cause.path,
        line: cause.line,
        value: None,
        limit: None,
        message,
        fix: FIX.to_owned(),
    }
}

/// True when the RFC 3339 stamp `text` is before `start`. The stamp is cut after its last digit, so
/// `start` is cut there too.
fn is_before(text: &str, start: SystemTime) -> Option<bool> {
    let fraction = text.split_once('.').map_or("", |(_, fraction)| fraction);
    let digits = fraction.bytes().take_while(u8::is_ascii_digit).take(9);
    let step = digits.fold(1_000_000_000, |step, _| step / 10);
    let start = start.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    let nanos = start.subsec_nanos() / step * step;
    let start = Duration::new(start.as_secs(), nanos);
    Some(rfc3339(text)? < SystemTime::UNIX_EPOCH + start)
}

/// The time of an RFC 3339 stamp such as `2026-11-29T06:36:30.701+01:00`, as nextest writes
/// it. `None` for any other text or a time before 1970.
fn rfc3339(text: &str) -> Option<SystemTime> {
    let (date, time) = text.split_once('T')?;
    let mut date_parts = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (
        date_parts.next()??,
        date_parts.next()??,
        date_parts.next()??,
    );
    let (clock, offset) = split_zone(time)?;
    let (whole, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
    let mut clock_parts = whole.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (
        clock_parts.next()??,
        clock_parts.next()??,
        clock_parts.next()??,
    );
    let nanos: u32 = format!("{fraction:0<9}").get(..9)?.parse().ok()?;
    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    let seconds = u64::try_from(seconds).ok()?;
    SystemTime::UNIX_EPOCH.checked_add(Duration::new(seconds, nanos))
}

/// The clock part of a time such as `06:36:30.701+01:00`, and its zone offset in seconds.
fn split_zone(time: &str) -> Option<(&str, i64)> {
    if let Some(clock) = time.strip_suffix('Z') {
        return Some((clock, 0));
    }
    let (clock, zone) = time.split_at(time.rfind(['+', '-'])?);
    let sign = if zone.starts_with('-') { -1 } else { 1 };
    let (hours, minutes) = zone.get(1..)?.split_once(':')?;
    let seconds = hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60;
    Some((clock, sign * seconds))
}

/// The days from 1970-01-01 to a date of the proleptic Gregorian calendar (H. Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The value of the attribute `name` in the start tag `tag`, with XML escapes undone.
pub(crate) fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))?;
    let value = &tag[start + name.len() + 3..];
    Some(unescape(&value[..value.find('"')?]))
}

/// The most characters between the `&` and the `;` of an escape: `#x` and 8 digits. The largest
/// character has 6 digits, and the longest name has 4.
const LONGEST_ESCAPE: usize = 10;

/// `text` with the XML escapes undone: the five names, and a character by its number (`&#10;`).
/// Each is read once, so `&amp;#10;` gives the text `&#10;`.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let (char, after) = escape(rest).unwrap_or(('&', rest));
        out.push(char);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The character of the escape that `text` starts with, without its `&`, and the text after it.
fn escape(text: &str) -> Option<(char, &str)> {
    let mut near = text.bytes().take(LONGEST_ESCAPE + 1);
    let end = near.position(|byte| byte == b';')?;
    let char = match &text[..end] {
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "amp" => '&',
        other => character(other.strip_prefix('#')?)?,
    };
    Some((char, &text[end + 1..]))
}

/// The character of an XML number, such as `10` or `xA`.
fn character(number: &str) -> Option<char> {
    // Rust reads a plus before a number. XML has none.
    if number.contains('+') {
        return None;
    }
    let code = match number.strip_prefix('x') {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => number.parse(),
    };
    char::from_u32(code.ok()?)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::checks::ParseContext;
    use crate::fixture::Fixture;
    use crate::parsers::sample::{context, cut, output};

    const CLEAN: &[u8] = include_bytes!("../../tests/data/parsers/test-clean.txt");
    const CLEAN_XML: &str = include_str!("../../tests/data/parsers/test-clean.xml");
    const FAILING: &[u8] = include_bytes!("../../tests/data/parsers/test-failing.txt");
    const FAILING_XML: &str = include_str!("../../tests/data/parsers/test-failing.xml");
    const FLAKY_XML: &str = include_str!("../../tests/data/parsers/test-flaky.xml");
    const NO_TEST: &[u8] = include_bytes!("../../tests/data/parsers/test-no-test.txt");
    const NO_TEST_XML: &str = include_str!("../../tests/data/parsers/test-no-test.xml");
    const COMPILE: &[u8] = include_bytes!("../../tests/data/parsers/test-compile-error.txt");

    /// 2026-11-29T05:00:00Z, before every recorded report's `timestamp`.
    const BEFORE_SAMPLES: u64 = 1_795_928_400;

    /// A checkout whose target folder holds `junit` as the nextest report, when given.
    fn checkout(name: &str, junit: Option<&str>) -> Fixture {
        let fixture = Fixture::new(name);
        if let Some(text) = junit {
            fixture.write("target/nextest/default/junit.xml", text);
        }
        fixture
    }

    /// The parse of a step in `fixture` that started before the samples were recorded.
    fn parsed(fixture: &Fixture, status: i32, stderr: &[u8]) -> crate::checks::CheckOutput {
        let started = ParseContext {
            spec: &crate::config::gates::ParseSpec::NONE,
            started: UNIX_EPOCH + Duration::from_secs(BEFORE_SAMPLES),
            ..context(fixture.root())
        };
        parse(&output(status, b"", stderr), &started).unwrap()
    }

    #[test]
    fn test_clean_sample_passes() {
        let fixture = checkout("parsers-test-clean", Some(CLEAN_XML));
        let parsed = parsed(&fixture, 0, CLEAN);
        assert_eq!(parsed.findings, []);
        assert_eq!(parsed.examined, 2);
    }

    #[test]
    fn nextest_store_without_a_bound_path_never_reads_the_fixed_file() {
        let fixture = checkout("parsers-unbound", Some(CLEAN_XML));
        let gates = crate::config::gates::GatesFile::from_toml(
            r#"version = 1
[repo]
default_branch = "main"
[[fast]]
id = "test"
program = "cargo"
args = ["nextest", "run", "--profile", "default", "--tool-config-file", "{nextest-junit}"]
timeout_s = 5
"#,
        )
        .unwrap();
        let ctx = ParseContext {
            spec: &gates.fast[0].parse,
            started: UNIX_EPOCH + Duration::from_secs(BEFORE_SAMPLES),
            ..context(fixture.root())
        };
        assert_eq!(parsed(&fixture, 0, CLEAN).examined, 2);
        assert_eq!(parse(&output(0, b"", CLEAN), &ctx).unwrap().examined, 0);
    }

    #[test]
    fn test_failing_sample_has_findings() {
        let fixture = checkout("parsers-test-failing", Some(FAILING_XML));
        let parsed = parsed(&fixture, 100, FAILING);
        assert_eq!(parsed.examined, 2);
        let finding = parsed.findings.first().unwrap();
        assert_eq!(finding.qm, "QM-38");
        assert_eq!(finding.path, Some(PathBuf::from("src/lib.rs")));
        assert_eq!(finding.line, Some(16));
        assert_eq!(
            finding.fix,
            "fix the test or the code; never delete the test"
        );
    }

    fn panic_finding(body: &str) -> Finding {
        let xml = format!(
            r#"<testsuites tests="1" timestamp="2026-11-29T05:30:00Z"><testsuite>
<testcase name="sum" classname="calc">{body}</testcase>
</testsuite></testsuites>"#
        );
        let root = Path::new("workspace");
        let ctx = ParseContext {
            started: UNIX_EPOCH + Duration::from_secs(BEFORE_SAMPLES),
            ..context(root)
        };
        let report = read_report(&xml, &ctx).unwrap();
        assert_eq!(report.examined, 1);
        assert_eq!(report.findings.len(), 1);
        report.findings.into_iter().next().unwrap()
    }

    #[test]
    fn panic_path_preserves_literal_cdata() {
        let found = panic_finding(
            "<failure><![CDATA[panicked at a&amp;b.rs:9:4:
expected <32>]]></failure>",
        );
        assert_eq!(found.path, Some(PathBuf::from("a&amp;b.rs")));
        assert_eq!(found.message, "test calc sum failed: expected <32>");
    }

    #[test]
    fn panic_path_uses_failure_text_without_the_repeated_attribute() {
        let found = panic_finding(
            r#"<failure message="thread &apos;sum&apos; panicked at src/lib.rs:4:9" type="test failure with exit code 101">thread &apos;sum&apos; panicked at src/lib.rs:4:9:
expected 4 &amp; got 5</failure>"#,
        );
        assert_eq!(found.path, Some(PathBuf::from("src/lib.rs")));
        assert_eq!(found.line, Some(4));
        assert_eq!(found.message, "test calc sum failed: expected 4 & got 5");
    }

    /// `node --test` and vitest write a line break in an attribute as `&#10;`.
    #[test]
    fn a_character_number_is_the_character() {
        assert_eq!(unescape("a&#10;b&#xA;c&#x1F600;"), "a\nb\nc\u{1f600}");
        assert_eq!(
            unescape("&amp;#10; &amp;lt; &lt;&gt;&quot;&apos;"),
            "&#10; &lt; <>\"'"
        );
        assert_eq!(
            unescape("a & b; &#; &#x110000; &other; &"),
            "a & b; &#; &#x110000; &other; &"
        );
    }

    /// A log with thousands of `&` and no `;` near them was read to its end for each `&`.
    #[test]
    fn the_end_of_an_escape_is_looked_for_only_near_its_start() {
        assert_eq!(unescape("&#x0010FFFF;"), "\u{10ffff}");
        let far = format!("&#{}10; &quot;", "0".repeat(40));
        assert_eq!(unescape(&far), far.replace("&quot;", "\""));
        assert_eq!(
            unescape("&#+10; &\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9};"),
            "&#+10; &\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9};"
        );
    }

    #[test]
    fn panic_path_ignores_examples_and_keeps_stderr_for_an_empty_failure() {
        let found = panic_finding(
            r"<system-out>panicked at example.rs:10:2:
example</system-out><!-- panicked at comment.rs:7:2: -->
<failure/><system-err>thread 'sum' panicked at C:\work\a &amp; b.rs:32:1:
bad sum</system-err>",
        );
        assert_eq!(found.path, Some(PathBuf::from(r"C:\work\a & b.rs")));
        assert_eq!(found.line, Some(32));
        assert_eq!(found.message, "test calc sum failed: bad sum");
    }

    #[test]
    fn panic_path_uses_regular_failure_after_a_retry() {
        let found = panic_finding(
            "<flakyError>panicked at first.rs:1:2:</flakyError>
             <error>panicked at last.rs:5:4:\nlast error</error>",
        );
        assert_eq!(found.path, Some(PathBuf::from("last.rs")));
        assert_eq!(found.line, Some(5));
        assert_eq!(found.message, "test calc sum failed: last error");
    }

    #[test]
    fn panic_path_requires_a_file_and_positive_coordinates() {
        for place in [
            "src/lib.rs:4:bad",
            "file:0:1",
            "file:2:0",
            ":2:3",
            "no file",
        ] {
            let found = panic_finding(&format!("<failure>panicked at {place}:\nreason</failure>"));
            assert_eq!(found.path, None, "{place}");
            assert_eq!(found.line, None, "{place}");
            assert_eq!(found.qm, "QM-38");
        }
    }

    #[test]
    fn test_empty_output_is_unknown() {
        // A report older than the step's start is from an earlier run, so it is not read.
        let fixture = checkout("parsers-test-empty", Some(CLEAN_XML));
        let later = ParseContext {
            spec: &crate::config::gates::ParseSpec::NONE,
            started: SystemTime::now() + Duration::from_secs(60),
            ..context(fixture.root())
        };
        let stale = parse(&output(0, b"", b""), &later).unwrap();
        assert_eq!(stale.examined, 0);
        assert_eq!(stale.findings, []);
        let none = checkout("parsers-test-no-test", Some(NO_TEST_XML));
        assert_eq!(parsed(&none, 4, NO_TEST).examined, 0);
    }

    /// A killed run can leave a nextest behind that writes its report after the next step started.
    #[test]
    fn a_test_run_from_before_the_step_is_not_read() {
        let time = UNIX_EPOCH + Duration::from_secs(BEFORE_SAMPLES);
        for (text, late_ms, is_before) in [
            ("2026-11-29T05:00:00.250Z", 251, true),
            ("2026-11-29T05:00:00.250Z", 250, false),
            ("2026-11-29T06:00:00.250+01:00", 249, false),
            // Whole seconds say nothing about the part of the second.
            ("2026-11-29T05:00:00Z", 999, false),
            ("2026-11-29T05:00:00Z", 1000, true),
        ] {
            let start = time + Duration::from_millis(late_ms) + Duration::from_micros(7);
            assert_eq!(super::is_before(text, start), Some(is_before), "{text}");
        }
    }

    #[test]
    fn test_malformed_output_is_unknown() {
        let text = String::from_utf8(cut(CLEAN_XML.as_bytes())).unwrap();
        let fixture = checkout("parsers-test-malformed", Some(&text));
        let parsed = parsed(&fixture, 0, CLEAN);
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn test_nonzero_exit_without_findings_fails() {
        let fixture = checkout("parsers-test-nonzero", None);
        let parsed = parsed(&fixture, 101, COMPILE);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error[E0425]: cannot find value `missing` in this scope"
        );
    }

    #[test]
    fn nextest_counts_each_case_once_per_binary() {
        let same_name = CLEAN_XML.replace("tests::adds_zero", "tests::adds");
        let other_binary =
            same_name.replacen("classname=\"fixture-pass\"", "classname=\"other\"", 1);
        for (report, expected) in [(other_binary, 2), (same_name, 0)] {
            let fixture = checkout("parsers-case-identity", Some(&report));
            assert_eq!(parsed(&fixture, 0, CLEAN).examined, expected);
        }
    }

    #[test]
    fn nextest_rejects_a_summary_that_lost_a_failure() {
        for field in ["failures", "errors"] {
            let xml = CLEAN_XML.replacen(&format!("{field}=\"0\""), &format!("{field}=\"1\""), 1);
            let fixture = checkout("parsers-lost-failure", Some(&xml));
            let report = parsed(&fixture, 0, CLEAN);
            assert_eq!(report.examined, 0, "{field}");
        }
    }

    #[test]
    fn nextest_rejects_a_clean_result_with_an_unresolved_suite_summary() {
        for field in ["failures", "errors"] {
            let xml = format!(
                r#"<testsuites tests="1" failures="0" errors="0" timestamp="2026-11-29T05:30:00Z">
                <testsuite {field}="1"><testcase name="first" classname="calc"/></testsuite>
                </testsuites>"#
            );
            let fixture = checkout("parsers-nested-summary", Some(&xml));
            let report = parsed(&fixture, 0, CLEAN);
            assert_eq!(report.examined, 0, "{field}");
            assert_eq!(report.findings, []);
        }
    }

    #[test]
    fn nextest_rejects_an_appended_report() {
        for tail in [
            FAILING_XML,
            "<testsuites",
            "data",
            r#"<?xml version="1.0"?>"#,
        ] {
            let xml = format!("{CLEAN_XML}{tail}");
            let fixture = checkout("parsers-appended", Some(&xml));
            assert_eq!(parsed(&fixture, 0, CLEAN).examined, 0);
        }
    }

    #[test]
    fn printed_failure_does_not_change_the_retry_message() {
        let xml = FLAKY_XML.replace("<system-out>", "<system-out>&lt;failure/&gt;");
        let fixture = checkout("parsers-retry-text", Some(&xml));
        let result = parsed(&fixture, 0, CLEAN);
        assert_eq!(result.findings.len(), 1);
        assert!(result.findings[0].message.contains("on a retry"));
    }

    #[test]
    fn retry_errors_remain_findings_after_a_zero_exit() {
        for tag in ["flakyError", "rerunError"] {
            let xml = FLAKY_XML.replace("flakyFailure", tag);
            let fixture = checkout(&format!("parsers-test-{tag}"), Some(&xml));
            let result = parsed(&fixture, 0, CLEAN);
            assert_eq!(result.examined, 2);
            assert_eq!(result.findings.len(), 1, "{tag}");
            assert_eq!(result.findings[0].qm, "QM-38");
            assert!(result.findings[0].message.contains("tests::adds"));
            assert!(!result.findings[0].message.contains("passed"));
        }
    }

    #[test]
    fn test_retry_attempts_are_findings() {
        let rerun = FLAKY_XML.replace("flakyFailure", "rerunFailure");
        for (name, report) in [("flaky", FLAKY_XML), ("rerun", rerun.as_str())] {
            let fixture = checkout(&format!("parsers-test-{name}"), Some(report));
            let parsed = parsed(&fixture, 0, CLEAN);
            assert_eq!(parsed.examined, 2);
            assert_eq!(parsed.findings.len(), 1, "{name}");
            let finding = &parsed.findings[0];
            assert_eq!(finding.qm, "QM-38");
            assert_eq!(finding.line, Some(16));
            assert!(
                finding.message.contains("on a retry"),
                "{}",
                finding.message
            );
        }
    }

    #[test]
    fn test_no_tests_to_run_asks_for_a_test() {
        let fixture = checkout("parsers-test-no-tests-to-run", Some(NO_TEST_XML));
        let parsed = parsed(&fixture, 4, NO_TEST);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(parsed.findings[0].qm, "QM-38");
        assert_eq!(parsed.findings[0].message, "error: no tests to run");
        assert_eq!(parsed.findings[0].fix, "add a test to the changed crate");
    }

    #[test]
    fn test_report_stamped_before_the_start_is_not_read() {
        // The file is new, but its `timestamp` says the run began before this step.
        let fixture = checkout("parsers-test-old-stamp", Some(CLEAN_XML));
        let parsed = parse(&output(0, b"", CLEAN), &context(fixture.root())).unwrap();
        assert_eq!(parsed.examined, 0);
        let stamp = UNIX_EPOCH + Duration::from_millis(1_795_930_713_254);
        assert_eq!(rfc3339("2026-11-29T06:38:33.254+01:00"), Some(stamp));
        assert_eq!(rfc3339("2026-11-29T05:38:33.254Z"), Some(stamp));
        assert_eq!(rfc3339("2026-11-29T04:38:33.254-01:00"), Some(stamp));
        assert_eq!(rfc3339("yesterday"), None);
    }
}
