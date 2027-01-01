//! What a unit may say.

use super::super::{Catalog, MeasureId};
use super::Answers;
use crate::engine::answer::{
    BaseCoverage, Claim, Coverage, Finding, Gap, LinkCount, LooksAt, Origin, Outcome, Place,
    Reason, Rests, SideCoverage, Sides, Value, judge,
};
use crate::engine::facts::{FactGroup, FactSet};
use crate::engine::{BitSet, Work};

const CYCLE: MeasureId = MeasureId("new-dependency-cycle");
const LENGTH: MeasureId = MeasureId("function-length");

fn work() -> Work {
    Work::new(100, None, FactSet::ALL)
}

#[test]
fn it_collects_what_belongs_to_a_due_row() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        catalog.find(LENGTH.0).unwrap(),
        catalog.find(CYCLE.0).unwrap(),
    ];
    let mut answers = Answers::new(&rows);
    assert!(answers.is_due(CYCLE));
    answers.looked(CYCLE, 3);
    answers.looked(CYCLE, 4);
    answers.finding(CYCLE, Finding::new(Place::project(), "a cycle"));
    let sides = Sides::head(Value::count(9));
    answers.value(LENGTH, Place::project(), sides, Rests::OnPlace);
    answers.population(LENGTH, [3.0, 1.0, 2.0]);
    answers.unknown(LENGTH, Gap::whole(Reason::TooDeep));
    let answers = answers.finish(Ok(()), &work());
    assert_eq!(answers[1].answers.examined, Some(7));
    assert_eq!(answers[1].answers.findings.len(), 1);
    assert_eq!(
        answers[0].answers.examined, None,
        "it never said that it looked"
    );
    assert_eq!(answers[0].population, [1.0, 2.0, 3.0, 9.0]);
    assert_eq!(answers[0].answers.others, 3);
    assert_eq!(answers[0].answers.gaps, [Gap::whole(Reason::TooDeep)]);
}

#[test]
fn a_row_that_is_not_due_is_ignored_and_a_wrong_claim_is_a_gap() {
    let catalog = Catalog::load().unwrap();
    let mut answers = Answers::new(&[catalog.find(CYCLE.0).unwrap()]);
    assert!(!answers.is_due(LENGTH));
    answers.looked(LENGTH, 1);
    answers.looked(CYCLE, 1);
    let sides = Sides::head(Value::count(9));
    answers.value(CYCLE, Place::project(), sides, Rests::OnScope);
    let answers = answers.finish(Ok(()), &work());
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].answers.gaps, [Gap::whole(Reason::NotReported)]);
}

#[test]
fn an_error_of_the_unit_is_a_gap_of_each_row() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        catalog.find(LENGTH.0).unwrap(),
        catalog.find(CYCLE.0).unwrap(),
    ];
    for row in Answers::new(&rows).finish(Err(Reason::WorkLimit), &work()) {
        assert_eq!(row.answers.gaps, [Gap::whole(Reason::WorkLimit)]);
    }
}

#[test]
fn an_error_that_the_unit_drops_still_counts() {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(CYCLE.0).unwrap();
    let coverage = {
        let one = [0].into_iter().collect::<BitSet>();
        let head = SideCoverage::new(one.clone(), one, Vec::new(), LinkCount::default());
        Coverage::new(head, BaseCoverage::NotNeeded, Origin::Fresh)
    };
    let outcome = |work: &Work| {
        let mut answers = Answers::new(&[row]);
        answers.looked(CYCLE, 10);
        let report = answers.finish(Ok(()), work).pop().unwrap();
        judge(Claim::Presence, LooksAt::Head, report.answers, &coverage)
    };
    assert!(matches!(outcome(&work()), Outcome::Clear { .. }));
    let stopped = work();
    assert!(stopped.draw(101).is_err());
    assert_eq!(stopped.stopped(), Some(Reason::WorkLimit));
    let missed = work();
    let graph = missed.given::<()>(&[FactGroup::Imports], Err(Reason::Deadline));
    assert!(graph.is_err());
    assert_eq!(missed.stopped(), None, "its other rows go on");
    for (work, reason) in [(stopped, Reason::WorkLimit), (missed, Reason::Deadline)] {
        let Outcome::Unknown { why, .. } = outcome(&work) else {
            panic!("clear after {reason:?}");
        };
        assert_eq!(why, [reason]);
    }
}

#[test]
fn a_fact_that_is_missing_touches_only_the_rows_that_declare_it() {
    let catalog = Catalog::load().unwrap();
    let rows = [
        catalog.find(LENGTH.0).unwrap(),
        catalog.find(CYCLE.0).unwrap(),
    ];
    let of = |groups: &[FactGroup]| {
        let work = work();
        for _ in 0..3 {
            let asked = work.given::<()>(groups, Err(Reason::ShallowHistory));
            assert_eq!(asked, Err(Reason::ShallowHistory));
        }
        let reports = Answers::new(&rows).finish(Ok(()), &work);
        reports.into_iter().map(|report| report.answers)
    };
    let graph: Vec<_> = of(&[FactGroup::Imports]).collect();
    assert_eq!((graph[0].gaps.len(), graph[1].gaps.len()), (0, 1));
    // Without a base the head is as it was, and nothing is new.
    let base: Vec<_> = of(&[FactGroup::Base]).collect();
    assert_eq!((base[0].gaps.len(), base[1].gaps.len()), (0, 0));
    assert_eq!(base[1].base_fault, Some(Reason::ShallowHistory));
}

#[test]
fn repeating_the_default_overload_comparison_keeps_mandatory_recovery() {
    let catalog = Catalog::load().unwrap();
    let mut row = catalog.find("goodput-under-overload").unwrap().clone();
    row.text.has_own_limit = true;
    let mut answers = Answers::new(&[&row]);
    let place = Place::project().named("shop recovered us");
    answers.minimum(row.id, &place, 1.0);
    let reports = answers.finish(Ok(()), &work());
    assert_eq!(reports[0].minimums.get(&place), Some(&1.0));
}

#[test]
fn explicitly_declared_availability_still_uses_each_entry_goal() {
    let catalog = Catalog::load().unwrap();
    let mut row = catalog.find("availability-bound").unwrap().clone();
    row.text.has_own_limit = true;
    let mut answers = Answers::new(&[&row]);
    let place = Place::project().named("a");
    let other = Place::project().named("b");
    answers.minimum(row.id, &place, 0.9);
    answers.informational_by_default(row.id, &other);
    let reports = answers.finish(Ok(()), &work());
    assert_eq!(reports[0].minimums.get(&place), Some(&0.9));
    assert!(reports[0].informational.contains(&other));
}

#[test]
fn changed_values_do_not_appear_twice_in_a_fixed_sample() {
    let catalog = Catalog::load().unwrap();
    let mut answers = Answers::new(&[catalog.find(LENGTH.0).unwrap()]);
    for n in [2, 9] {
        answers.value(
            LENGTH,
            Place::project(),
            Sides::head(Value::count(n)),
            Rests::OnPlace,
        );
    }
    answers.sample(LENGTH, vec![2., 1.], 1);
    let reports = answers.finish(Ok(()), &work());
    assert_eq!(reports[0].population, [1., 2.]);
    assert_eq!(reports[0].answers.others, 1);
    assert_eq!(reports[0].answers.values.len(), 2);
}
