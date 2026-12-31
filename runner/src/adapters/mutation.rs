//! The adapter `mutation`: what the file `mutants.json` says for each row.
//!
//! It starts nothing. The check `mutants` tries the changes, and hands its report over itself; a
//! step of a project can also name such a file.

use std::collections::{BTreeMap, BTreeSet};

use super::tool_reports::{Fact, Seen, answer};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use crate::mutants::{Mutant, MutantKind, MutantReport, MutantState, ReportScope};

/// The adapter.
pub(super) const ADAPTER: Mutation = Mutation;

/// The adapter for reports of mutants.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mutation;

/// The only item of each row when the report comes from this run.
const ITEM: &str = "mutants";

const LIVE: &str = "live-mutants-changed-lines";
const EMPTIED: &str = "emptied-functions";
const SCORE: &str = "mutation-score";
const SUBSUMING: &str = "subsuming-mutation-score";
const EQUAL: &str = "compiler-equal-mutants";
const RELEVANT: &str = "commit-relevant-mutants";
const PIE: &str = "pie-sensitivity";
const WITNESS: &str = "self-witness-share";

/// The rows about the change, and those about a sample.
const OF_CHANGE: [&str; 5] = [LIVE, EMPTIED, WITNESS, EQUAL, RELEVANT];
const OF_SAMPLE: [&str; 5] = [SCORE, SUBSUMING, EQUAL, RELEVANT, PIE];

/// The unit of the whole in a share.
const ALL: &str = "all";

impl Adapter for Mutation {
    fn name(&self) -> &'static str {
        "mutation"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(answer(request, |row, report| {
            seen(row, &MutantReport::parse(report.text.as_bytes())?)
        }))
    }
}

/// What `report` says for the rows that it is about, as the answer of this adapter. A row that the
/// run did not compute is not in it.
pub(crate) fn of_run(report: &MutantReport) -> Evidence {
    let mut evidence = Evidence {
        format: 1,
        request: String::new(),
        request_hash: String::new(),
        adapter: Mutation.name().to_owned(),
        tool: "mutants".to_owned(),
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        tree: report.tree.clone(),
        done: BTreeMap::new(),
        more_items: BTreeMap::new(),
        left_out: Vec::new(),
        facts: Vec::new(),
        probe_facts: BTreeMap::new(),
        complete: true,
    };
    let rows = match report.scope {
        ReportScope::Change => OF_CHANGE,
        ReportScope::Sample => OF_SAMPLE,
    };
    for row in rows {
        let is_computed = match row {
            EQUAL => report.compared.is_some(),
            RELEVANT => !report.both_sides.is_empty(),
            _ => true,
        };
        if !is_computed {
            continue;
        }
        match seen(row, report) {
            Ok(Seen { facts, fault, .. }) => {
                evidence
                    .facts
                    .extend(facts.into_iter().map(|own| fact(row, own)));
                if let Some(reason) = fault {
                    evidence.left_out.push(LeftOut::new(row, ITEM, reason));
                } else {
                    evidence.done.insert(row.to_owned(), vec![ITEM.to_owned()]);
                }
            }
            Err(reason) => evidence.left_out.push(LeftOut::new(row, ITEM, reason)),
        }
    }
    evidence
}

fn fact(row: &str, own: Fact) -> EvidenceFact {
    EvidenceFact {
        row: row.to_owned(),
        item: ITEM.to_owned(),
        path: own.path,
        line: own.line,
        value: own.value,
        base: None,
        unit: own.unit.map(str::to_owned),
        tries: None,
        name: Some(own.name),
        text: Some(own.words).filter(|words| !words.is_empty()),
    }
}

/// What the report says for one row.
fn seen(row: &str, report: &MutantReport) -> Result<Seen, Reason> {
    let is_sample = report.scope == ReportScope::Sample;
    let needs_sample = [SCORE, SUBSUMING, PIE].contains(&row);
    let needs_change = [LIVE, EMPTIED, WITNESS].contains(&row);
    if (needs_sample && !is_sample) || (needs_change && is_sample) {
        // The report is about other lines than the row.
        return Err(Reason::NotReported);
    }
    if [SCORE, SUBSUMING].contains(&row) && !report.asked_all() {
        // What nobody noticed is then unknown, and the share would be too high.
        return Err(Reason::PartUnread);
    }
    match row {
        LIVE => Ok(survivors(report)),
        EMPTIED => Ok(emptied(report)),
        SCORE => Ok(score(report)),
        SUBSUMING => Ok(subsuming(report)),
        EQUAL => equal(report),
        RELEVANT => relevant(report),
        PIE => pie(report),
        WITNESS => witness(report),
        _ => Err(Reason::UnknownForm),
    }
}

/// Each change of a changed line that every test passes with. One is unknown when some were not
/// tried.
fn survivors(report: &MutantReport) -> Seen {
    let all = report.mutants.iter();
    let all: Vec<&Mutant> = all.filter(|own| own.kind != MutantKind::Emptied).collect();
    let survived = all.iter().filter(|own| own.state == MutantState::Survived);
    let facts = survived.map(|own| Fact {
        name: format!("{}: {}", own.function, name(own)),
        path: Some(own.path.clone()),
        line: Some(own.line),
        value: 1.0,
        words: format!("no test notices {}", words(own)),
        ..Fact::default()
    });
    Seen {
        facts: facts.collect(),
        fault: (is_open(&all) || report.above_limit > 0).then_some(Reason::PartUnread),
        ..Seen::default()
    }
}

fn name(own: &Mutant) -> String {
    if own.now.is_empty() {
        format!("without `{}`", own.was)
    } else {
        format!("`{}`", own.now)
    }
}

fn words(own: &Mutant) -> String {
    if own.now.is_empty() {
        format!("when `{}` is left out", own.was)
    } else {
        format!("`{}` in place of `{}`", own.now, own.was)
    }
}

fn is_open(all: &[&Mutant]) -> bool {
    all.iter().any(|own| own.state.is_open())
}

/// Each function whose every body of the kind "does nothing" passes all tests.
fn emptied(report: &MutantReport) -> Seen {
    let mut groups: BTreeMap<_, Vec<&Mutant>> = BTreeMap::new();
    let all = report.mutants.iter();
    for own in all.filter(|own| own.kind == MutantKind::Emptied) {
        let key = (&own.path, own.line, &own.function);
        groups.entry(key).or_default().push(own);
    }
    let mut out = Seen::default();
    for ((path, line, function), own) in groups {
        if own.iter().all(|own| own.state == MutantState::Survived) {
            out.facts.push(Fact {
                name: function.clone(),
                path: Some(path.clone()),
                line: Some(line),
                value: 1.0,
                words: "no test notices when it does nothing".to_owned(),
                ..Fact::default()
            });
        } else if is_open(&own) && !own.iter().any(|own| own.state.is_noticed()) {
            out.fault = Some(Reason::PartUnread);
        }
    }
    if report.above_limit > 0 {
        out.fault = Some(Reason::PartUnread);
    }
    out
}

/// A share as the unit reads it: two facts with one name.
fn share(name: &str, unit: &'static str, part: usize, whole: usize) -> [Fact; 2] {
    let fact = |own: &'static str, count: usize| Fact {
        name: name.to_owned(),
        unit: Some(own),
        value: f64::from(u32::try_from(count).unwrap_or(u32::MAX)),
        ..Fact::default()
    };
    [fact(unit, part), fact(ALL, whole)]
}

fn shares(facts: impl IntoIterator<Item = [Fact; 2]>) -> Seen {
    Seen {
        facts: facts.into_iter().flatten().collect(),
        ..Seen::default()
    }
}

/// Those that a test noticed, of all that a test ran.
fn score(report: &MutantReport) -> Seen {
    let tried: Vec<&Mutant> = report
        .mutants
        .iter()
        .filter(|own| own.state.is_tried())
        .collect();
    let noticed = tried.iter().filter(|own| own.state.is_noticed()).count();
    shares([share("noticed", "noticed", noticed, tried.len())])
}

/// The same without those that say nothing more: one that every test notices that also notices
/// another one is left out, and of equal ones only one counts. Nothing shows which of the survivors
/// are the same, so each counts.
fn subsuming(report: &MutantReport) -> Seen {
    let noticed = report.mutants.iter();
    let noticed = noticed.filter(|own| own.state == MutantState::Noticed);
    let sets = noticed.map(|own| own.noticed_by.iter().map(String::as_str).collect());
    // One that broke the program has no test, so it is not known which others say the same.
    let sets: BTreeSet<BTreeSet<&str>> = sets.filter(|own: &BTreeSet<_>| !own.is_empty()).collect();
    let is_smallest = |own: &&BTreeSet<&str>| {
        !sets
            .iter()
            .any(|other| other != *own && other.is_subset(own))
    };
    let kept = sets.iter().filter(is_smallest).count();
    let survived = report.mutants.iter();
    let survived = survived.filter(|own| own.state == MutantState::Survived);
    shares([share("noticed", "noticed", kept, kept + survived.count())])
}

/// How many the compiler makes the same program from.
fn equal(report: &MutantReport) -> Result<Seen, Reason> {
    if report.compared.is_none() {
        return Err(Reason::NotReported);
    }
    let equal = report.mutants.iter();
    let equal = equal.filter(|own| own.state == MutantState::Equal);
    let count = u32::try_from(equal.count()).unwrap_or(u32::MAX);
    Ok(Seen {
        facts: vec![Fact {
            name: "equal".to_owned(),
            value: f64::from(count),
            ..Fact::default()
        }],
        ..Seen::default()
    })
}

/// Those of unchanged lines that the change made to say something else.
fn relevant(report: &MutantReport) -> Result<Seen, Reason> {
    if report.both_sides.is_empty() {
        return Err(Reason::NotReported);
    }
    let own = report.both_sides.iter();
    let own = own.filter(|own| !own.noticed_by.is_empty() && own.noticed_by != own.noticed_before);
    let count = own.count();
    Ok(shares([share(
        "relevant",
        "relevant",
        count,
        report.both_sides.len(),
    )]))
}

/// How many tests run a place, how many of those see another value, and how many of these fail. A
/// place that no test runs says nothing about the last two.
fn pie(report: &MutantReport) -> Result<Seen, Reason> {
    let known = report.mutants.iter();
    let known = known.filter(|own| own.state.is_tried() || own.state == MutantState::Unreached);
    let known = known.filter_map(|own| Some((own, usize::try_from(own.infected?).ok()?)));
    let (mut places, mut ran, mut other, mut noticed) = (0, 0, 0, 0);
    for (own, infected) in known {
        places += 1;
        ran += own.reached_by.len();
        other += infected;
        noticed += own.noticed_by.len().min(infected);
    }
    let tests = usize::try_from(report.tests_asked).unwrap_or(usize::MAX);
    if places == 0 || tests == 0 {
        return Err(Reason::Undefined);
    }
    let mut all = vec![share("run", "part", ran, places * tests)];
    if ran > 0 {
        all.push(share("see another value", "part", other, ran));
    }
    if other > 0 {
        all.push(share("fail", "part", noticed, other));
    }
    Ok(shares(all))
}

/// Those that only tests of the same change notice. When all code is new, that says nothing.
fn witness(report: &MutantReport) -> Result<Seen, Reason> {
    if report.is_all_new {
        return Err(Reason::Undefined);
    }
    let noticed = report.mutants.iter();
    let noticed: Vec<&Mutant> = noticed.filter(|own| !own.noticed_by.is_empty()).collect();
    if noticed.is_empty() {
        return Err(Reason::Undefined);
    }
    let own = noticed.iter().filter(|own| own.new_tests_only).count();
    Ok(shares([share("new tests only", "new", own, noticed.len())]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sample with one noticed change, and one that the tests which were asked did not notice.
    fn sample(asked: u32, second: MutantState) -> MutantReport {
        let mut report = MutantReport::new(String::new(), ReportScope::Sample);
        (report.tests_asked, report.tests_all) = (asked, 4);
        let own = |id, state| Mutant {
            id,
            path: "src/fee.rs".to_owned(),
            line: id,
            kind: MutantKind::Edge,
            function: "fee".to_owned(),
            was: "a < b".to_owned(),
            now: "a <= b".to_owned(),
            advice: String::new(),
            state,
            reached_by: vec!["one".to_owned()],
            noticed_by: Vec::new(),
            new_tests_only: false,
            why: None,
            infected: None,
        };
        report.mutants = vec![own(1, MutantState::Noticed), own(2, second)];
        report
    }

    #[test]
    fn a_share_needs_the_answer_of_each_test() {
        let whole = seen(SCORE, &sample(4, MutantState::Survived)).unwrap();
        let values: Vec<f64> = whole.facts.iter().map(|own| own.value).collect();
        assert_eq!(values, [1.0, 2.0]);
        let part = sample(3, MutantState::NotTried);
        for row in [SCORE, SUBSUMING] {
            assert_eq!(seen(row, &part).unwrap_err(), Reason::PartUnread, "{row}");
        }
    }

    #[test]
    fn a_change_whose_tests_do_not_end_is_not_noticed() {
        let slow = seen(SCORE, &sample(4, MutantState::Slow)).unwrap();
        let values: Vec<f64> = slow.facts.iter().map(|own| own.value).collect();
        assert_eq!(values, [1.0, 1.0]);
        let mut change = sample(4, MutantState::Slow);
        change.scope = ReportScope::Change;
        assert_eq!(seen(LIVE, &change).unwrap().fault, Some(Reason::PartUnread));
    }
}
