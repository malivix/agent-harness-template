//! Reads `JUnit` XML, with the reader of the present steps.

use super::{Fact, Seen};
use crate::engine::answer::Reason;
use crate::parsers::test::{TestCase, attribute, lacks_cases, report_root, test_cases};

/// The tests that ran. A report without one proves nothing.
fn cases(text: &str) -> Result<Vec<TestCase<'_>>, Reason> {
    let root = report_root(text).ok_or(Reason::ReportCut)?;
    let cases = test_cases(root.0, root.1).ok_or(Reason::ReportCut)?;
    if cases.is_empty() {
        return Err(Reason::PartUnread);
    }
    Ok(cases)
}

/// Why the report is not whole: each suite must list all tests that it had.
fn fault(text: &str) -> Option<Reason> {
    lacks_cases(text).then_some(Reason::PartUnread)
}

/// The name of a test: the group that the report gives it, and its own name.
fn fact(case: &TestCase<'_>, value: f64) -> Fact {
    let own = attribute(case.tag, "name").unwrap_or_default();
    let group = attribute(case.tag, "classname").filter(|group| !group.is_empty());
    Fact {
        name: group.map_or_else(|| own.clone(), |group| format!("{group}::{own}")),
        path: attribute(case.tag, "file"),
        line: attribute(case.tag, "line").and_then(|line| line.parse().ok()),
        value,
        words: words(case),
        ..Fact::default()
    }
}

/// How it failed: the first line that the report has about it.
fn words(case: &TestCase<'_>) -> String {
    let Some((_, text)) = &case.failure else {
        return String::new();
    };
    let mut lines = text.lines().map(str::trim);
    let first = lines.find(|line| !line.is_empty() && !line.starts_with('<'));
    first.map_or_else(
        || "it failed".to_owned(),
        |line| format!("it failed: {line}"),
    )
}

/// Each test with a failed attempt. A test that passed in a second attempt is among them.
pub(super) fn failures(text: &str) -> Result<Seen, Reason> {
    let cases = cases(text)?;
    let failed = cases.iter().filter(|case| case.failure.is_some());
    Ok(Seen {
        facts: failed.map(|case| fact(case, 1.0)).collect(),
        fault: fault(text),
        ..Seen::default()
    })
}

/// Each test with 1 when an attempt failed, else 0.
pub(super) fn results(text: &str) -> Result<Seen, Reason> {
    let value = |case: &TestCase<'_>| f64::from(u8::from(case.failure.is_some()));
    Ok(Seen {
        facts: cases(text)?
            .iter()
            .map(|case| fact(case, value(case)))
            .collect(),
        fault: fault(text),
        ..Seen::default()
    })
}

/// Each test with its seconds.
pub(super) fn times(text: &str) -> Result<Seen, Reason> {
    let mut seen = Seen {
        fault: fault(text),
        ..Seen::default()
    };
    for case in cases(text)? {
        let time = attribute(case.tag, "time").and_then(|time| time.parse::<f64>().ok());
        match time.filter(|time| time.is_finite() && *time >= 0.0) {
            Some(time) => seen.facts.push(Fact {
                unit: Some("s"),
                ..fact(&case, time)
            }),
            None => seen.fault = Some(Reason::PartUnread),
        }
    }
    Ok(seen)
}

/// The examples of documents, when their tool writes this form: failed ones, and how many did not
/// run. The report leaves the reason of the latter out, so they have one name together.
pub(super) fn examples(text: &str) -> Result<Seen, Reason> {
    let mut seen = failures(text)?;
    let skipped = u32::try_from(text.matches("<skipped").count()).unwrap_or(u32::MAX);
    if skipped > 0 {
        seen.facts.push(Fact {
            name: "examples that do not run".to_owned(),
            value: f64::from(skipped),
            ..Fact::default()
        });
    }
    Ok(seen)
}
