//! Joint edits matter only along real dependencies, once per commit.
use super::{Made, count_of, outcome, path, path_of};
use crate::engine::answer::{Outcome, Reason};
use crate::measures::{Catalog, Crossing, RunWhen, UNITS, run};
use crate::parsers::facts::{Beside, Case, CaseCommit};
use std::collections::BTreeSet;

const ROW: &str = "unstable-interface-crossing";
const USERS: &str = "unstable interface";
const BOTH: &str = "crossing";

fn edits(times: usize, paths: impl IntoIterator<Item = String>) -> CaseCommit {
    CaseCommit {
        times,
        author: String::new(),
        title: String::new(),
        files: paths
            .into_iter()
            .map(|name| (name.into(), (1, 0)))
            .collect(),
    }
}
fn project(n: usize, clients: usize, needs: usize) -> Case {
    let head = (1..=clients)
        .map(|i| (i, 0))
        .chain((1..=needs).map(|i| (0, clients + i)))
        .collect();
    let mut case = Made {
        count: n,
        head,
        base: BTreeSet::new(),
    }
    .case();
    case.past.push(edits(47, ["other.txt".into()]));
    case
}
fn answer(case: &Case, name: &str) -> (u64, Crossing) {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    let judged = case.judge(row, unit, Beside::NOTHING).unwrap();
    let Outcome::Found { rows, .. } = judged.outcome else {
        panic!("{:?}", judged.outcome)
    };
    let ((found, _), mark) = rows
        .iter()
        .zip(judged.crossings)
        .find(|((f, _), _)| path_of(f) == path(0) && f.place.name.as_deref() == Some(name))
        .unwrap();
    (count_of(found), mark)
}
#[test]
fn the_year_is_requested_only_for_explicit_runs_of_this_measure() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
    assert!(crate::measures::history::OF_YEAR.contains(&ROW));
}
#[test]
fn count_only_users_that_changed_together_at_least_three_times() {
    let mut case = project(30, 15, 0);
    case.past.push(edits(2, (0..30).map(path)));
    case.past
        .push(edits(1, (0..=12).map(path).chain((16..30).map(path))));
    assert_eq!(answer(&case, USERS), (12, Crossing::Beyond));
    assert_eq!(answer(&case, BOTH), (0, Crossing::NoMark));
    case.past[2] = edits(1, (0..=10).map(path));
    assert_eq!(answer(&case, USERS), (10, Crossing::NoMark));
}
#[test]
fn both_directions_must_have_at_least_five_repeated_neighbors() {
    let mut case = project(30, 5, 6);
    case.past.push(edits(3, (0..=11).map(path)));
    assert_eq!(answer(&case, BOTH), (5, Crossing::Beyond));
    case.past[1] = edits(3, (0..=11).filter(|i| *i != 5).map(path));
    assert_eq!(answer(&case, BOTH), (4, Crossing::NoMark));
}
#[test]
fn a_new_user_and_a_single_shared_change_are_insufficient() {
    let mut case = project(30, 12, 0);
    case.past.push(edits(3, (0..=11).map(path)));
    case.own.push(edits(1, [path(0), path(12)]));
    assert_eq!(answer(&case, USERS), (11, Crossing::Beyond));
}
#[test]
fn a_small_population_still_gets_counts() {
    let mut case = project(29, 12, 0);
    case.past.push(edits(3, (0..=12).map(path)));
    assert_eq!(answer(&case, USERS), (12, Crossing::TooFew));
}
#[test]
fn a_moved_interface_keeps_edits_from_its_previous_path() {
    let mut case = project(30, 12, 0);
    let base = case.base.as_mut().unwrap();
    base.remove(&path(0));
    let text = "def run(): pass\n".to_owned();
    case.files.insert(path(0), text.clone());
    base.insert("old.py".to_owned(), text);
    case.past
        .push(edits(3, (1..=12).map(path).chain(["old.py".to_owned()])));
    assert_eq!(answer(&case, USERS), (12, Crossing::Beyond));
}
#[test]
fn forty_nine_commits_leave_the_result_open() {
    let mut case = project(30, 12, 0);
    case.past.push(edits(2, (0..=12).map(path)));
    let result = outcome(ROW, &case);
    assert!(
        matches!(&result,Outcome::Unknown{why,..} if why.contains(&Reason::TooFewValues)),
        "{result:?}"
    );
}
