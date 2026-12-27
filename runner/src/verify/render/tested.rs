//! What a run says about the tests of a step: those that a time limit stopped, and many failed ones.

use std::time::Duration;

use super::unread::grouped;
use crate::message::{Problem, count};
use crate::parsers::evidence::{BuildTime, FailedTest, TestsSeen};
use crate::parsers::generic::TEST_FIX;
use crate::record::Finding;

/// The most failed tests that stand with their reasons in one list. More have only their places.
const WITH_REASON: usize = 10;

/// The failed tests that stand one below the other as problems of their own.
const SINGLY: usize = 6;

/// The titles of the lists.
pub(crate) const ENDLESS: &str = "never ended";
const FAILED: &str = "failed";

/// The line of each failed test.
fn list(tests: &[FailedTest]) -> Vec<String> {
    let has_reasons = tests.len() <= WITH_REASON;
    let line = |test: &FailedTest| {
        let mut test = test.clone();
        if !has_reasons && !test.name.is_empty() {
            test.cause.reason.clear();
        }
        test.line()
    };
    tests.iter().map(line).collect()
}

/// `problem` of a step that stopped at `limit`, with what `seen` says, and the words for the last
/// line. The tests that never ended stand first: they are why the time was over.
pub(super) fn stopped(
    mut problem: Problem,
    limit: Duration,
    seen: &TestsSeen,
) -> (Problem, String) {
    let (open, failed) = (seen.open.len(), seen.failed.len());
    let of_all = |number: usize| match seen.total.and_then(|all| usize::try_from(all).ok()) {
        Some(all) if all >= number => {
            let all = count(all, "test");
            format!("{} of {all}", number_of(number))
        }
        _ => count(number, "test"),
    };
    let mut result = "time limit".to_owned();
    match (open, failed) {
        (0, 0) => {}
        (0, _) => {
            problem.fact = format!("{}, and {} had failed", problem.fact, of_all(failed));
            result = format!("{result}; {} failed", count(failed, "test"));
        }
        (_, 0) => {
            problem.fact = format!("{}: {} never ended", problem.fact, of_all(open));
            result = format!("{result}; {} never ended", count(open, "test"));
        }
        (_, _) => {
            problem.fact = format!(
                "{}: {} never ended, and {} failed",
                problem.fact,
                of_all(open),
                number_of(failed)
            );
            let failed = count(failed, "test");
            result = format!("{result}; {failed} failed, {} never ended", number_of(open));
        }
    }
    if open > 0 {
        problem.lists.push((ENDLESS.to_owned(), seen.open.clone()));
    }
    if failed > 0 {
        problem.lists.push((FAILED.to_owned(), list(&seen.failed)));
    }
    problem.notes.extend(notes(limit, seen));
    (problem, result)
}

fn number_of(number: usize) -> String {
    grouped(u64::try_from(number).unwrap_or(u64::MAX))
}

/// What is not known about a stopped run, and where its time went.
fn notes(limit: Duration, seen: &TestsSeen) -> Vec<String> {
    let mut notes = Vec::new();
    match seen.build {
        BuildTime::Open => {
            notes.push("compiling had not ended, so not all tests could start".to_owned());
        }
        // Less than a tenth of the time is no reason.
        BuildTime::Took(took) if took * 10 >= limit => {
            let took = took.as_secs();
            notes.push(format!("compiling took {took} s of that time"));
        }
        BuildTime::Took(_) | BuildTime::None => {}
    }
    if seen.is_empty() {
        return notes;
    }
    if seen.open.is_empty() {
        notes.push("the output does not name the test that still ran".to_owned());
    }
    if seen.failed.is_empty() && seen.passed > 0 {
        let passed = grouped(seen.passed);
        notes.push(format!("no test had failed; {passed} had passed"));
    }
    let named = seen.failed.iter().filter(|test| !test.name.is_empty());
    let unknown = named.filter(|test| test.cause.reason.is_empty()).count();
    if unknown > 0 {
        let whose = if unknown == 1 {
            "the reason of 1 failure is".to_owned()
        } else {
            format!("the reasons of {} failures are", number_of(unknown))
        };
        notes.push(format!(
            "{whose} not in the output: the program was stopped before it printed them"
        ));
    }
    notes
}

/// True when each of `findings` is about a test, or about what kept tests from starting.
fn are_tests(findings: &[&Finding]) -> bool {
    findings.iter().all(|one| one.fix == TEST_FIX)
}

/// One problem for very many failed tests of the step `id`, so that a run has room for their
/// names. `None` for a few, which stand alone, and for other findings.
pub(super) fn many(id: &str, findings: &[&Finding], result: &str) -> Option<Problem> {
    if findings.len() <= SINGLY || !are_tests(findings) {
        return None;
    }
    let test = |one: &&Finding| {
        let (name, reason) = parts(&one.message).unwrap_or(("", &one.message));
        let mut cause = crate::parsers::evidence::Cause::new(reason);
        cause.path.clone_from(&one.path);
        cause.line = one.line;
        FailedTest {
            name: name.to_owned(),
            cause,
        }
    };
    let tests: Vec<FailedTest> = findings.iter().map(test).collect();
    let mut problem = Problem::new(id, format!("{result} failed"));
    problem.lists.push((FAILED.to_owned(), list(&tests)));
    Some(problem)
}

/// The name and the rest in the message of a failed test, such as `test a::b failed: no file`. A
/// name can have the word `failed` too.
pub(super) fn parts(message: &str) -> Option<(&str, &str)> {
    let own = message.strip_prefix("test ")?;
    let ends = [" failed: ", " failed before or on a retry"];
    // The values of a test stand in brackets behind its name.
    let is_name = |at: &usize| own[..*at].matches('[').count() == own[..*at].matches(']').count();
    let all = ends.iter().flat_map(|end| own.match_indices(end));
    let all = all.map(|(at, _)| at);
    let first = all.clone().filter(is_name).min().or_else(|| all.min());
    let at = first.or_else(|| own.strip_suffix(" failed").map(str::len))?;
    let rest = own[at..].strip_prefix(" failed").unwrap_or_default();
    Some((&own[..at], rest.strip_prefix(": ").unwrap_or(rest.trim())))
}
