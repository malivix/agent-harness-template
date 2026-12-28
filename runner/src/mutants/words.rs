//! What the screen says about a report. It claims no more than the tests that ran, and it gives no
//! share and no verdict: some of these changes do no harm.

use std::collections::BTreeMap;
use std::path::Path;

use super::{Mutant, MutantKind, MutantReport, MutantState, ReportScope};
use crate::message::{Place, Problem, count};

/// The most changes that are named.
const MOST: usize = 10;

/// The most tests that are named for one of them.
const TESTS: usize = 3;

/// The most lines without a test that are named.
const PLACES: usize = 3;

/// The text about a report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// The changes that no test notices, those that say most first.
    pub problems: Vec<Problem>,
    /// How many there are.
    pub survived: usize,
    /// What was tried, in one line.
    pub summary: String,
    /// What limits the answer.
    pub notes: Vec<String>,
}

/// One change as people count them: `true` and `false` in place of a body are one.
#[derive(Debug)]
struct Change<'a> {
    mutants: Vec<&'a Mutant>,
    state: MutantState,
}

impl<'a> Change<'a> {
    fn first(&self) -> &'a Mutant {
        self.mutants[0]
    }

    fn tests(&self) -> usize {
        self.first().reached_by.len()
    }
}

/// Puts `report` into words for the check `id`.
#[must_use]
pub fn words(id: &str, report: &MutantReport) -> Words {
    let changes = changes(report);
    if changes.is_empty() {
        return Words {
            summary: "no changed line to try".to_owned(),
            notes: notes(report, &changes),
            ..Words::default()
        };
    }
    let survivors = ranked(&changes);
    Words {
        problems: survivors
            .iter()
            .take(MOST)
            .map(|own| problem(id, own))
            .collect(),
        survived: survivors.len(),
        summary: summary(report, &changes),
        notes: notes(report, &changes),
    }
}

fn changes(report: &MutantReport) -> Vec<Change<'_>> {
    let mut groups: BTreeMap<_, Vec<&Mutant>> = BTreeMap::new();
    for own in &report.mutants {
        let part = if own.kind == MutantKind::Emptied {
            0
        } else {
            own.id
        };
        let key = (&own.path, own.line, own.kind, part);
        groups.entry(key).or_default().push(own);
    }
    let mut all: Vec<Change<'_>> = groups.into_values().map(change).collect();
    all.sort_by_key(|own| own.first().id);
    all
}

/// The answer of `mutants`, which are one change.
fn change(mut mutants: Vec<&Mutant>) -> Change<'_> {
    let first = |states: &[MutantState]| {
        let mut own = mutants.iter().map(|own| own.state);
        own.find(|state| states.contains(state))
    };
    // A test that notices one of the two checks the function.
    let state = first(&[MutantState::Noticed, MutantState::Slow])
        .or_else(|| first(&[MutantState::NotTried]))
        .or_else(|| first(&[MutantState::Unreached, MutantState::Equal]))
        .unwrap_or(MutantState::Survived);
    // The one with the state stands for both.
    mutants.sort_by_key(|own| own.state != state);
    Change { mutants, state }
}

/// The survivors, the most telling first. Each function has one before any has a second.
fn ranked<'a>(changes: &'a [Change<'_>]) -> Vec<&'a Change<'a>> {
    let survived = changes.iter();
    let mut all: Vec<_> = survived
        .filter(|own| own.state == MutantState::Survived)
        .collect();
    all.sort_by_key(|own| {
        let first = own.first();
        (first.kind, std::cmp::Reverse(own.tests()), first.id)
    });
    let mut seen: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut turns: Vec<(usize, &Change<'_>)> = Vec::new();
    for own in all {
        let first = own.first();
        let turn = seen.entry((&first.path, &first.function)).or_default();
        turns.push((*turn, own));
        *turn += 1;
    }
    turns.sort_by_key(|(turn, _)| *turn);
    turns.into_iter().map(|(_, own)| own).collect()
}

fn problem(id: &str, change: &Change<'_>) -> Problem {
    let own = change.first();
    let fact = match own.kind {
        MutantKind::Emptied => format!("no test notices when `{}` does nothing", own.function),
        MutantKind::LeftOutCall => format!("no test notices when `{}` is left out", own.was),
        MutantKind::TurnedCondition | MutantKind::AndOr | MutantKind::Edge => {
            format!("no test notices `{}` in place of `{}`", own.now, own.was)
        }
    };
    let what = match (own.kind, &change.mutants[..]) {
        (MutantKind::Emptied, [_, other, ..]) => {
            let (one, two) = (&own.now, &other.now);
            format!("the body returned `{one}`, and then `{two}`, at once; ")
        }
        (MutantKind::Emptied, _) if own.now.is_empty() => "the body was empty; ".to_owned(),
        (MutantKind::Emptied, _) => format!("the body returned `{}` at once; ", own.now),
        _ => String::new(),
    };
    let ran = if own.kind == MutantKind::Emptied {
        "it"
    } else {
        "this line"
    };
    let tests = count(change.tests(), "test");
    let names = few(own.reached_by.iter().map(String::as_str), TESTS);
    let mut problem = Problem::new(id, fact)
        .at(Some(Place::new(Path::new(&own.path), Some(own.line))))
        .note(format!("{what}{tests} ran {ran} and passed: {names}"));
    if own.kind == MutantKind::Emptied && !own.was.is_empty() {
        problem.quote = vec![own.was.clone()];
    }
    if own.advice.is_empty() {
        problem
    } else {
        problem.help(own.advice.clone())
    }
}

/// The first `most` names, and that there are more.
fn few<'a>(names: impl ExactSizeIterator<Item = &'a str>, most: usize) -> String {
    let more = names.len().saturating_sub(most);
    let shown: Vec<&str> = names.take(most).collect();
    let shown = shown.join(", ");
    if more == 0 {
        shown
    } else {
        format!("{shown} and {more} more")
    }
}

fn summary(report: &MutantReport, changes: &[Change<'_>]) -> String {
    let number = |states: &[MutantState]| {
        let own = changes.iter().filter(|own| states.contains(&own.state));
        own.count()
    };
    let noticed = number(&[MutantState::Noticed, MutantState::Slow]);
    let survived = number(&[MutantState::Survived]);
    let unreached = number(&[MutantState::Unreached]);
    let equal = number(&[MutantState::Equal]);
    let all = noticed + survived + unreached + equal;
    let mut text = format!("{noticed} of {} noticed", count(all, "change"));
    if survived > 0 {
        text = format!("{text}, {survived} not noticed");
    }
    if unreached > 0 {
        text = format!("{text}, {unreached} on a line that no test runs");
    }
    if equal > 0 {
        text = format!("{text}, {equal} without an effect");
    }
    let open = number(&[MutantState::NotTried]);
    let open = open + usize::try_from(report.above_limit).unwrap_or(usize::MAX);
    if open > 0 {
        text = format!("{text}; {} not tried", count(open, "change"));
    }
    let tests = report.tests_all.saturating_sub(report.tests_asked);
    if tests > 0 {
        let tests = usize::try_from(tests).unwrap_or(usize::MAX);
        text = format!("{text}; {} not tried", count(tests, "slow test"));
    }
    if report.tests_left_out {
        text.push_str("; the programs below `tests/` were not tried");
    }
    text
}

fn notes(report: &MutantReport, changes: &[Change<'_>]) -> Vec<String> {
    let mut notes = Vec::new();
    let place = |own: &Change<'_>| format!("{}:{}", own.first().path, own.first().line);
    let unreached = changes.iter();
    let unreached = unreached.filter(|own| own.state == MutantState::Unreached);
    let places: Vec<String> = unreached.map(place).collect();
    if !places.is_empty() {
        let names = few(places.iter().map(String::as_str), PLACES);
        notes.push(format!("no test runs {names}"));
    }
    if !report.tests_failing.is_empty() {
        let failing = report.tests_failing.iter().map(String::as_str);
        let names = few(failing, TESTS);
        notes.push(format!(
            "left out, because it fails without a change: {names}"
        ));
    }
    for (language, why) in &report.left_out {
        notes.push(format!("{language} was not tried: {why}"));
    }
    let time = changes.iter().any(|own| own.state == MutantState::NotTried);
    let is_part = time || report.tests_all > report.tests_asked || report.above_limit > 0;
    if is_part && report.scope == ReportScope::Change {
        notes.push("try all: `cargo xtask verify mutants --no-limit`".to_owned());
    }
    notes
}

#[cfg(test)]
mod tests;
