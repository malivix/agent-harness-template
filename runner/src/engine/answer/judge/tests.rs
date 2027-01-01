//! Both tables of section A.2 of the design, and the two laws behind them.

use std::path::Path;
use std::sync::Arc;

use super::super::{
    Amount, BaseCoverage, BaseMatch, BaseValue, Bound, Claim, Comparison, Coverage, Direction,
    Finding, Gap, LineRange, LinkCount, LooksAt, Measurement, Newness, Origin, Outcome, PairKind,
    Place, Reason, Rests, RowAnswers, SideCoverage, Sides, Value,
};
use crate::counted::assert_linear;
use crate::engine::BitSet;

/// A row that sees each finding at the head.
fn judge(claim: Claim, answers: RowAnswers, coverage: &Coverage) -> Outcome {
    super::judge(claim, LooksAt::Head, answers, coverage)
}

/// A row that sees a finding only beside the base.
fn compare(claim: Claim, answers: RowAnswers, coverage: &Coverage) -> Outcome {
    super::judge(claim, LooksAt::Both, answers, coverage)
}

const CLEAR: LinkCount = LinkCount {
    certain: 0,
    doubtful: 0,
    missing: 0,
};
const DOUBTFUL: LinkCount = LinkCount {
    certain: 0,
    doubtful: 1,
    missing: 0,
};
const CERTAIN: LinkCount = LinkCount {
    certain: 1,
    doubtful: 0,
    missing: 0,
};

fn path(text: &str) -> Arc<Path> {
    Arc::from(Path::new(text))
}

fn place(file: &str) -> Place {
    Place::lines(&path(file), LineRange { first: 3, last: 9 })
}

fn gap() -> Gap {
    Gap::file(&path("big.rs"), Reason::TooLarge)
}

#[derive(Clone, Copy, PartialEq)]
enum Read {
    All,
    Part,
}

/// Files 0 and 1 are expected. The second one is missing in `Part`.
fn side(read: Read, links: LinkCount) -> SideCoverage {
    let expected: BitSet = [0, 1].into_iter().collect();
    match read {
        Read::All => SideCoverage::new(expected.clone(), expected, Vec::new(), links),
        Read::Part => {
            let first = [0].into_iter().collect();
            SideCoverage::new(expected, first, vec![gap()], links)
        }
    }
}

fn on(head: SideCoverage) -> Coverage {
    Coverage::new(head, BaseCoverage::NotNeeded, Origin::Fresh)
}

fn full() -> Coverage {
    on(side(Read::All, CLEAR))
}

fn with_bases(bases: Vec<SideCoverage>) -> Coverage {
    let bases = BaseCoverage::Known(bases);
    Coverage::new(side(Read::All, CLEAR), bases, Origin::Fresh)
}

fn finding(links: LinkCount, at_base: Vec<BaseMatch>) -> Finding {
    Finding {
        links,
        at_base,
        ..Finding::new(place("a.rs"), "here")
    }
}

fn found(findings: Vec<Finding>) -> RowAnswers {
    RowAnswers {
        examined: Some(5),
        findings,
        ..RowAnswers::default()
    }
}

fn silent() -> RowAnswers {
    found(Vec::new())
}

fn value(amount: Amount, rests: Rests) -> RowAnswers {
    values(vec![Measurement {
        place: place("a.rs"),
        sides: Sides::head(Value::exact(amount)),
        rests,
    }])
}

fn values(values: Vec<Measurement>) -> RowAnswers {
    RowAnswers {
        examined: Some(5),
        values,
        ..RowAnswers::default()
    }
}

#[test]
fn a_checked_scope_needs_all_files_and_an_explicit_link_review() {
    let known = |read, rests, checked| {
        let mut answers = value(Amount::Number(3.0), rests);
        answers.is_weighed = checked;
        answers.values[0].sides.bases = vec![BaseValue::same(Value::exact(Amount::Number(2.0)))];
        let coverage = with_bases(vec![side(read, DOUBTFUL)]);
        let Outcome::Found { rows, .. } = judge(Claim::Value, answers, &coverage) else {
            return false;
        };
        matches!(rows[0].0.sides.bases[0], BaseValue::Known { .. })
    };
    assert!(known(Read::All, Rests::CheckedScope, true));
    assert!(!known(Read::Part, Rests::CheckedScope, true));
    assert!(!known(Read::All, Rests::CheckedScope, false));
    assert!(!known(Read::All, Rests::OnScope, true));
}

/// The number of findings and their bound.
fn size(outcome: &Outcome) -> Option<(usize, Bound)> {
    match outcome {
        Outcome::Found { rows, bound, .. } => Some((rows.len(), *bound)),
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => None,
    }
}

fn why(outcome: &Outcome) -> &[Reason] {
    match outcome {
        Outcome::Unknown { why, .. } => why,
        Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Found { .. }
        | Outcome::NotHere => &[],
    }
}

fn is_clear(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Clear { .. })
}

fn newness(claim: Claim, at_base: Vec<BaseMatch>, coverage: &Coverage) -> Newness {
    match judge(claim, found(vec![finding(CLEAR, at_base)]), coverage) {
        Outcome::Found { rows, .. } => rows[0].1.clone(),
        other @ (Outcome::Clear { .. }
        | Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere) => {
            panic!("nothing found: {other:?}")
        }
    }
}

// The first table: is it here?

#[test]
fn presence_with_findings() {
    let one = || found(vec![finding(CERTAIN, Vec::new())]);
    let all = judge(Claim::Presence, one(), &full());
    assert_eq!(size(&all), Some((1, Bound::Exact)));
    let part = judge(Claim::Presence, one(), &on(side(Read::Part, CLEAR)));
    assert_eq!(size(&part), Some((1, Bound::AtLeast)));
    let Outcome::Found { open, .. } = part else {
        panic!("not found");
    };
    assert_eq!(open, [gap()], "the gaps are listed");
    let doubt = judge(Claim::Presence, one(), &on(side(Read::All, DOUBTFUL)));
    assert_eq!(size(&doubt), Some((1, Bound::AtLeast)));
}

#[test]
fn presence_without_findings() {
    assert!(is_clear(&judge(Claim::Presence, silent(), &full())));
    let part = judge(Claim::Presence, silent(), &on(side(Read::Part, CLEAR)));
    assert_eq!(why(&part), [Reason::TooLarge]);
    let doubt = judge(Claim::Presence, silent(), &on(side(Read::All, DOUBTFUL)));
    assert_eq!(why(&doubt), [Reason::UnclearLink]);
}

#[test]
fn a_presence_row_uses_only_certain_links() {
    let doubt = found(vec![finding(DOUBTFUL, Vec::new())]);
    let outcome = judge(Claim::Presence, doubt, &full());
    assert_eq!(why(&outcome), [Reason::UnclearLink]);
}

#[test]
fn absence_with_findings() {
    let two = || {
        found(vec![
            finding(CLEAR, Vec::new()),
            finding(DOUBTFUL, Vec::new()),
        ])
    };
    let outcome = judge(Claim::Absence, two(), &full());
    // The one with a doubtful user is dropped and counted.
    assert_eq!(size(&outcome), Some((1, Bound::AtLeast)));
    let Outcome::Found { open, .. } = outcome else {
        panic!("not found");
    };
    assert_eq!(open, [place("a.rs").gap(Reason::UnclearLink)]);
    let part = judge(Claim::Absence, two(), &on(side(Read::Part, CLEAR)));
    assert_eq!(why(&part), [Reason::TooLarge, Reason::UnclearLink]);
    let only = found(vec![finding(CLEAR, Vec::new())]);
    let all = judge(Claim::Absence, only, &full());
    assert_eq!(size(&all), Some((1, Bound::Exact)));
}

#[test]
fn absence_without_findings() {
    assert!(is_clear(&judge(Claim::Absence, silent(), &full())));
    let part = judge(Claim::Absence, silent(), &on(side(Read::Part, CLEAR)));
    assert_eq!(why(&part), [Reason::TooLarge]);
    let dropped = found(vec![finding(DOUBTFUL, Vec::new())]);
    let outcome = judge(Claim::Absence, dropped, &full());
    assert_eq!(why(&outcome), [Reason::UnclearLink], "dropped is not clear");
    let used = found(vec![finding(CERTAIN, Vec::new())]);
    assert!(!is_clear(&judge(Claim::Absence, used, &full())));
}

#[test]
fn values_of_the_whole_scope() {
    let count = || value(Amount::Count(7), Rests::OnScope);
    let all = judge(Claim::Value, count(), &full());
    assert_eq!(size(&all), Some((1, Bound::Exact)));
    let part = judge(Claim::Value, count(), &on(side(Read::Part, CLEAR)));
    assert_eq!(size(&part), Some((1, Bound::AtLeast)), "a sum");
    let mean = value(Amount::Number(0.5), Rests::OnScope);
    let outcome = judge(Claim::Value, mean, &on(side(Read::Part, CLEAR)));
    assert_eq!(why(&outcome), [Reason::TooLarge, Reason::PartUnread]);
}

#[test]
fn a_value_of_a_place_does_not_care_for_other_files() {
    let mean = || value(Amount::Number(0.5), Rests::OnPlace);
    let elsewhere = judge(Claim::Value, mean(), &on(side(Read::Part, CLEAR)));
    assert_eq!(size(&elsewhere), Some((1, Bound::Exact)));
    let own = Gap {
        lines: Some(LineRange::one(5)),
        ..Gap::file(&path("a.rs"), Reason::UnknownForm)
    };
    let expected: BitSet = [0].into_iter().collect();
    let here = SideCoverage::new(expected.clone(), expected, vec![own], CLEAR);
    let outcome = judge(Claim::Value, mean(), &on(here));
    assert_eq!(why(&outcome), [Reason::PartUnread, Reason::UnknownForm]);
}

#[test]
fn a_share_of_nothing_is_unknown() {
    let share = value(Amount::Share { part: 0, whole: 0 }, Rests::OnScope);
    let outcome = judge(Claim::Value, share, &full());
    assert_eq!(why(&outcome), [Reason::Undefined]);
}

#[test]
fn a_base_value_loses_its_bound_with_its_files() {
    let known = |amount| BaseValue::same(Value::exact(amount));
    let of = |head, base| {
        let sides = Sides {
            head: Value::exact(head),
            bases: vec![known(base)],
        };
        let rests = Rests::OnScope;
        let place = place("a.rs");
        let answers = values(vec![Measurement {
            place,
            sides,
            rests,
        }]);
        match judge(
            Claim::Value,
            answers,
            &with_bases(vec![side(Read::Part, CLEAR)]),
        ) {
            Outcome::Found { rows, .. } => rows[0].0.sides.clone(),
            other @ (Outcome::Clear { .. }
            | Outcome::Unchanged { .. }
            | Outcome::NoneNew { .. }
            | Outcome::Unknown { .. }
            | Outcome::NotHere) => {
                panic!("no value: {other:?}")
            }
        }
    };
    let counts = of(Amount::Count(9), Amount::Count(4));
    let BaseValue::Known { value, .. } = counts.bases[0] else {
        panic!("no base value");
    };
    assert_eq!(value.bound, Bound::AtLeast);
    let compared = counts.compare(Direction::Above);
    assert_eq!(compared, Comparison::NotComparable);
    let numbers = of(Amount::Number(9.0), Amount::Number(4.0));
    assert_eq!(numbers.bases, [BaseValue::Unknown(Reason::TooLarge)]);
}

#[test]
fn nothing_expected() {
    for claim in [Claim::Presence, Claim::Absence, Claim::Value] {
        let empty = on(SideCoverage::default());
        let outcome = judge(claim, RowAnswers::default(), &empty);
        assert_eq!(outcome, Outcome::NotHere);
        let gaps = vec![Gap::whole(Reason::Unreadable)];
        let no_list = SideCoverage::new(BitSet::default(), BitSet::default(), gaps, CLEAR);
        let unlisted = judge(claim, silent(), &on(no_list));
        assert_eq!(why(&unlisted)[0], Reason::Unreadable);
    }
}

#[test]
fn files_without_anything_to_look_at() {
    let nothing = RowAnswers {
        examined: Some(0),
        ..RowAnswers::default()
    };
    let outcome = judge(Claim::Presence, nothing, &full());
    assert_eq!(outcome, Outcome::NotHere, "never a pass over 0 items");
}

#[test]
fn the_unit_did_not_look() {
    for claim in [Claim::Presence, Claim::Absence, Claim::Value] {
        let outcome = judge(claim, RowAnswers::default(), &full());
        assert_eq!(why(&outcome), [Reason::NotReported]);
        let part = judge(claim, RowAnswers::default(), &on(side(Read::Part, CLEAR)));
        assert_eq!(why(&part), [Reason::TooLarge, Reason::NotReported]);
    }
}

#[test]
fn a_value_row_without_a_value_is_unknown() {
    let outcome = judge(Claim::Value, silent(), &full());
    assert_eq!(why(&outcome), [Reason::NotReported]);
}

#[test]
fn a_file_without_a_named_gap_is_still_a_gap() {
    let expected: BitSet = [0, 1].into_iter().collect();
    let read = [0].into_iter().collect();
    let head = SideCoverage::new(expected, read, Vec::new(), CLEAR);
    let outcome = judge(Claim::Presence, silent(), &on(head));
    assert_eq!(why(&outcome), [Reason::PartUnread]);
}

#[test]
fn a_gap_of_the_unit_counts_like_one_of_the_engine() {
    let answers = RowAnswers {
        gaps: vec![gap()],
        ..silent()
    };
    let outcome = judge(Claim::Absence, answers, &full());
    assert_eq!(why(&outcome), [Reason::TooLarge]);
}

#[test]
fn every_outcome_says_where_its_facts_come_from() {
    let stored = Origin::Stored { oldest: 7 };
    let with = |head| Coverage::new(head, BaseCoverage::NotNeeded, stored);
    let clear = judge(Claim::Presence, silent(), &with(side(Read::All, CLEAR)));
    let unknown = judge(Claim::Presence, silent(), &with(side(Read::Part, CLEAR)));
    let one = found(vec![finding(CLEAR, Vec::new())]);
    let here = judge(Claim::Presence, one, &with(side(Read::All, CLEAR)));
    for outcome in [clear, unknown, here] {
        match outcome {
            Outcome::Found { origin, .. }
            | Outcome::Clear { origin, .. }
            | Outcome::Unchanged { origin, .. }
            | Outcome::NoneNew { origin, .. }
            | Outcome::Unknown { origin, .. } => assert_eq!(origin, stored),
            Outcome::NotHere => panic!("something was expected"),
        }
    }
}

// The second table: is it new?

#[test]
fn a_partner_at_the_base_makes_it_old() {
    let base = with_bases(vec![side(Read::All, CLEAR)]);
    for claim in [Claim::Presence, Claim::Absence] {
        assert_eq!(newness(claim, vec![BaseMatch::There], &base), Newness::Old);
    }
    // It is old even if another file of the base was not read.
    let part = with_bases(vec![side(Read::Part, CLEAR)]);
    let old = newness(Claim::Presence, vec![BaseMatch::There], &part);
    assert_eq!(old, Newness::Old);
}

#[test]
fn no_partner_in_a_base_that_was_read_makes_it_new() {
    let base = with_bases(vec![side(Read::All, CLEAR)]);
    for claim in [Claim::Presence, Claim::Absence] {
        let gone = newness(claim, vec![BaseMatch::NotThere], &base);
        assert_eq!(gone, Newness::New);
    }
}

#[test]
fn an_unread_base_or_a_doubtful_user_makes_it_not_known() {
    let part = with_bases(vec![side(Read::Part, CLEAR)]);
    for claim in [Claim::Presence, Claim::Absence] {
        let open = newness(claim, vec![BaseMatch::NotThere], &part);
        assert_eq!(open, Newness::NotKnown(gap()));
    }
    let doubt = place("a.rs").gap(Reason::UnclearLink);
    let base = with_bases(vec![side(Read::All, CLEAR)]);
    let open = newness(
        Claim::Absence,
        vec![BaseMatch::NotKnown(doubt.clone())],
        &base,
    );
    assert_eq!(open, Newness::NotKnown(doubt));
}

#[test]
fn new_means_absent_at_each_of_two_bases() {
    let read = || side(Read::All, CLEAR);
    let both = with_bases(vec![read(), read()]);
    let of = |matches, coverage: &Coverage| newness(Claim::Presence, matches, coverage);
    let (there, gone) = (BaseMatch::There, BaseMatch::NotThere);
    let twice = vec![gone.clone(), gone.clone()];
    assert_eq!(of(twice.clone(), &both), Newness::New);
    assert_eq!(of(vec![gone.clone(), there.clone()], &both), Newness::Old);
    let second_unread = with_bases(vec![read(), side(Read::Part, CLEAR)]);
    assert_eq!(of(twice, &second_unread), Newness::NotKnown(gap()));
    assert_eq!(of(vec![there, gone.clone()], &second_unread), Newness::Old);
    // The unit must answer for each base.
    let missing = Newness::NotKnown(place("a.rs").gap(Reason::NotReported));
    assert_eq!(of(vec![gone], &both), missing);
}

#[test]
fn without_a_base_nothing_is_new() {
    let coverage = |bases| Coverage::new(side(Read::All, CLEAR), bases, Origin::Fresh);
    let shallow = coverage(BaseCoverage::Unknown(Reason::ShallowHistory));
    let open = newness(Claim::Presence, Vec::new(), &shallow);
    let gap = place("a.rs").gap(Reason::ShallowHistory);
    assert_eq!(open, Newness::NotKnown(gap));
    let not_asked = newness(
        Claim::Presence,
        Vec::new(),
        &coverage(BaseCoverage::NotNeeded),
    );
    assert_eq!(not_asked, Newness::NotAsked);
    // A known base without an entry is a fault of the engine, never "new".
    let none = newness(Claim::Presence, Vec::new(), &with_bases(Vec::new()));
    assert!(matches!(none, Newness::NotKnown(_)));
}

// A row that sees a finding only beside the base.

#[test]
fn nothing_gone_needs_the_whole_base() {
    let head = || side(Read::All, CLEAR);
    let over = |bases| Coverage::new(head(), bases, Origin::Fresh);
    for claim in [Claim::Presence, Claim::Absence] {
        let of = |coverage: &Coverage| compare(claim, silent(), coverage);
        let read = with_bases(vec![side(Read::All, CLEAR), side(Read::All, CLEAR)]);
        assert!(is_clear(&of(&read)));
        let part = with_bases(vec![side(Read::All, CLEAR), side(Read::Part, CLEAR)]);
        assert_eq!(why(&of(&part)), [Reason::TooLarge]);
        let Outcome::Unknown { open, .. } = of(&part) else {
            panic!("not unknown");
        };
        assert_eq!(open, [gap()], "the gap of the base is named");
        assert_eq!(
            why(&of(&with_bases(vec![unlinked()]))),
            [Reason::UnclearLink]
        );
        let shallow = over(BaseCoverage::Unknown(Reason::ShallowHistory));
        assert_eq!(why(&of(&shallow)), [Reason::ShallowHistory]);
        let none = of(&with_bases(Vec::new()));
        assert_eq!(why(&none), [Reason::NoMergeBase]);
        let not_asked = of(&over(BaseCoverage::NotNeeded));
        assert_eq!(why(&not_asked), [Reason::UndeclaredFact]);
        // A row that sees everything at the head does not care.
        for coverage in [&part, &shallow] {
            assert!(is_clear(&judge(claim, silent(), coverage)));
        }
    }
}

#[test]
fn findings_beside_an_unread_base_are_not_all() {
    let one = || found(vec![finding(CLEAR, vec![BaseMatch::NotThere])]);
    let part = with_bases(vec![side(Read::Part, CLEAR)]);
    let here = compare(Claim::Presence, one(), &part);
    assert_eq!(size(&here), Some((1, Bound::AtLeast)));
    let all = compare(
        Claim::Presence,
        one(),
        &with_bases(vec![side(Read::All, CLEAR)]),
    );
    assert_eq!(size(&all), Some((1, Bound::Exact)));
}

#[test]
fn the_last_file_of_a_kind_can_be_gone() {
    let bases = |side| BaseCoverage::Known(vec![side]);
    let gone = |base| Coverage::new(SideCoverage::default(), bases(base), Origin::Fresh);
    let nothing = RowAnswers::default;
    let full = gone(side(Read::All, CLEAR));
    assert_eq!(
        why(&compare(Claim::Presence, nothing(), &full)),
        [Reason::NotReported]
    );
    assert!(is_clear(&compare(Claim::Presence, silent(), &full)));
    let part = compare(Claim::Presence, silent(), &gone(side(Read::Part, CLEAR)));
    assert_eq!(why(&part), [Reason::TooLarge]);
    let never = compare(Claim::Presence, nothing(), &gone(SideCoverage::default()));
    assert_eq!(never, Outcome::NotHere);
}

#[test]
fn a_fault_of_the_unit_at_the_base_counts_like_no_base() {
    let base = with_bases(vec![side(Read::All, CLEAR)]);
    let with = |answers| RowAnswers {
        base_fault: Some(Reason::WorkLimit),
        ..answers
    };
    let nothing = compare(Claim::Presence, with(silent()), &base);
    assert_eq!(why(&nothing), [Reason::WorkLimit]);
    let of = |at_base| with(found(vec![finding(CLEAR, vec![at_base])]));
    let Outcome::Found { rows, .. } = judge(Claim::Presence, of(BaseMatch::NotThere), &base) else {
        panic!("not found");
    };
    let open = place("a.rs").gap(Reason::WorkLimit);
    assert_eq!(rows[0].1, Newness::NotKnown(open));
    let Outcome::Found { rows: seen, .. } = judge(Claim::Presence, of(BaseMatch::There), &base)
    else {
        panic!("not found");
    };
    assert_eq!(seen[0].1, Newness::Old, "it was seen there");
}

// A row about the run.

#[test]
fn a_row_about_the_run_expects_no_file() {
    let run = |gaps| on(SideCoverage::of_run(gaps));
    for claim in [Claim::Presence, Claim::Absence] {
        assert!(is_clear(&judge(claim, silent(), &run(Vec::new()))));
        let cut = judge(claim, silent(), &run(vec![Gap::whole(Reason::ReportCut)]));
        assert_eq!(why(&cut), [Reason::ReportCut]);
        let one = found(vec![finding(CLEAR, Vec::new())]);
        let here = judge(claim, one, &run(Vec::new()));
        assert_eq!(size(&here), Some((1, Bound::Exact)));
    }
    let nothing_said = judge(Claim::Presence, RowAnswers::default(), &run(Vec::new()));
    assert_eq!(why(&nothing_said), [Reason::NotReported]);
    // Without a word that it is about the run, nobody knows what was to be read.
    let unnamed = judge(Claim::Presence, silent(), &on(SideCoverage::default()));
    assert_eq!(why(&unnamed), [Reason::PartUnread]);
}

// Values that the change does not touch.

/// A change of documents alone has no file in the scope of a row about functions.
#[test]
fn a_change_without_a_file_for_the_row_leaves_its_values_as_they_were() {
    let others = || RowAnswers {
        others: 500,
        ..silent()
    };
    let nothing = SideCoverage::default;
    let of = |answers, coverage: &Coverage| judge(Claim::Value, answers, coverage);
    let known = Coverage::new(
        nothing(),
        BaseCoverage::Known(vec![nothing()]),
        Origin::Fresh,
    );
    assert!(matches!(
        of(others(), &known),
        Outcome::Unchanged { others: 500, .. }
    ));
    // Nobody knows what the change touches.
    for bases in [
        BaseCoverage::Unknown(Reason::NoMergeBase),
        BaseCoverage::NotNeeded,
    ] {
        let open = Coverage::new(nothing(), bases, Origin::Fresh);
        assert!(matches!(of(others(), &open), Outcome::Unknown { .. }));
    }
    // A gap or a link in doubt is a reason of its own.
    let gaps = RowAnswers {
        gaps: vec![gap()],
        ..others()
    };
    assert!(matches!(of(gaps, &known), Outcome::Unknown { .. }));
    let links = SideCoverage::new(BitSet::default(), BitSet::default(), Vec::new(), DOUBTFUL);
    let open = Coverage::new(links, BaseCoverage::Known(vec![nothing()]), Origin::Fresh);
    assert!(matches!(of(others(), &open), Outcome::Unknown { .. }));
}

#[test]
fn a_change_that_touches_no_value_has_an_answer() {
    let others = || RowAnswers {
        others: 500,
        ..silent()
    };
    let origin = Origin::Fresh;
    let outcome = judge(Claim::Value, others(), &full());
    assert_eq!(
        outcome,
        Outcome::Unchanged {
            others: 500,
            origin
        }
    );
    let part = judge(Claim::Value, others(), &on(side(Read::Part, CLEAR)));
    assert_eq!(why(&part), [Reason::TooLarge]);
}

/// Without a merge base every place counts as one of the others, also one that the change touches.
#[test]
fn without_a_base_nobody_knows_that_a_value_is_unchanged() {
    let others = || RowAnswers {
        others: 500,
        ..silent()
    };
    let of = |bases| {
        let coverage = Coverage::new(side(Read::All, CLEAR), bases, Origin::Fresh);
        judge(Claim::Value, others(), &coverage)
    };
    for reason in [Reason::NoMergeBase, Reason::ShallowHistory] {
        assert_eq!(why(&of(BaseCoverage::Unknown(reason))), [reason]);
    }
    let none = of(BaseCoverage::Known(Vec::new()));
    assert_eq!(why(&none), [Reason::NoMergeBase]);
    let base = of(BaseCoverage::Known(vec![side(Read::All, CLEAR)]));
    assert!(matches!(base, Outcome::Unchanged { others: 500, .. }));
}

#[test]
fn a_moved_item_loses_its_bound_with_the_file_it_came_from() {
    let of = |pair, from: Option<&str>| {
        let old = BaseValue::Known {
            value: Value::count(5),
            pair,
            path: from.map(path),
        };
        let measured = Measurement {
            place: place("a.rs"),
            sides: Sides {
                head: Value::count(10),
                bases: vec![old],
            },
            rests: Rests::OnPlace,
        };
        let base = with_bases(vec![side(Read::Part, CLEAR)]);
        let Outcome::Found { rows, .. } = judge(Claim::Value, values(vec![measured]), &base) else {
            panic!("no value");
        };
        rows[0].0.sides.compare(Direction::Above)
    };
    // The gap is in `big.rs`.
    assert_eq!(of(PairKind::Same, None), Comparison::Worse);
    assert_eq!(of(PairKind::Moved, Some("old.rs")), Comparison::Worse);
    assert_eq!(
        of(PairKind::Moved, Some("big.rs")),
        Comparison::NotComparable
    );
    assert_eq!(of(PairKind::Moved, None), Comparison::NotComparable);
}

// The two laws of section F, over every small case.

fn rank(newness: &Newness) -> u8 {
    match newness {
        Newness::Old => 0,
        Newness::NotKnown(_) => 1,
        Newness::New => 2,
        Newness::NotAsked => 3,
    }
}

#[test]
fn a_damaged_base_never_makes_a_finding_new() {
    let matches = [
        BaseMatch::There,
        BaseMatch::NotThere,
        BaseMatch::NotKnown(gap()),
    ];
    for case in 0..9 {
        let pair = vec![matches[case % 3].clone(), matches[case / 3].clone()];
        for damage in 1..4 {
            let whole = with_bases(vec![side(Read::All, CLEAR), side(Read::All, CLEAR)]);
            let read = |bit| {
                if damage & bit == 0 {
                    Read::All
                } else {
                    Read::Part
                }
            };
            let part = with_bases(vec![side(read(1), CLEAR), side(read(2), CLEAR)]);
            let before = newness(Claim::Presence, pair.clone(), &whole);
            let after = newness(Claim::Presence, pair.clone(), &part);
            assert!(rank(&after) <= rank(&before), "{pair:?}: {after:?}");
        }
    }
}

#[test]
fn damage_never_makes_an_answer_clear() {
    let answers = |case: usize| match case {
        0 => RowAnswers::default(),
        1 => silent(),
        2 => found(vec![finding(CLEAR, Vec::new())]),
        3 => found(vec![finding(DOUBTFUL, Vec::new())]),
        4 => value(Amount::Count(3), Rests::OnScope),
        5 => value(Amount::Number(3.0), Rests::OnPlace),
        _ => RowAnswers {
            gaps: vec![gap()],
            ..silent()
        },
    };
    for claim in [Claim::Presence, Claim::Absence, Claim::Value] {
        for case in 0..7 {
            for damaged in [
                side(Read::Part, CLEAR),
                side(Read::All, DOUBTFUL),
                side(Read::Part, DOUBTFUL),
            ] {
                let outcome = judge(claim, answers(case), &on(damaged));
                assert!(!is_clear(&outcome), "{claim:?} {case}: {outcome:?}");
                assert_ne!(outcome, Outcome::NotHere, "{claim:?} {case}");
            }
            for damaged in [
                side(Read::Part, CLEAR),
                side(Read::All, DOUBTFUL),
                unlinked(),
            ] {
                let base = with_bases(vec![side(Read::All, CLEAR), damaged]);
                let outcome = compare(claim, answers(case), &base);
                assert!(!is_clear(&outcome), "{claim:?} {case}: {outcome:?}");
                assert_ne!(outcome, Outcome::NotHere, "{claim:?} {case}");
            }
            let whole = judge(claim, answers(case), &full());
            assert!(!is_clear(&whole) || case == 1, "{claim:?} {case}");
        }
    }
}

// What a second reader of this module found.

fn unlinked() -> SideCoverage {
    let missing = LinkCount {
        certain: 9,
        doubtful: 0,
        missing: 1,
    };
    side(Read::All, missing)
}

#[test]
fn an_unresolved_link_at_the_base_can_hide_the_partner() {
    let base = with_bases(vec![unlinked()]);
    let open = newness(Claim::Presence, vec![BaseMatch::NotThere], &base);
    let gap = place("a.rs").gap(Reason::UnclearLink);
    assert_eq!(open, Newness::NotKnown(gap));
    // The unit saw a certain user there, or that the item did not exist. No link changes that.
    let used = newness(Claim::Absence, vec![BaseMatch::NotThere], &base);
    assert_eq!(used, Newness::New);
}

#[test]
fn an_unresolved_link_at_the_head_can_be_the_only_user() {
    let one = found(vec![finding(CLEAR, Vec::new())]);
    let outcome = judge(Claim::Absence, one, &on(unlinked()));
    assert_eq!(why(&outcome), [Reason::UnclearLink]);
}

#[test]
fn everything_is_new_against_an_empty_base() {
    let base = with_bases(vec![SideCoverage::default()]);
    let of = newness(Claim::Presence, vec![BaseMatch::NotThere], &base);
    assert_eq!(of, Newness::New);
}

#[test]
fn many_gaps_and_many_values_of_one_file_take_a_search_for_each() {
    let file = path("a.rs");
    let lines = |first, last| LineRange { first, last };
    assert_linear(1_000, |count| {
        let numbers = 0..u32::try_from(count).unwrap();
        let gaps = numbers.clone().map(|number| Gap {
            lines: Some(lines(number * 10 + 5, number * 10 + 5)),
            ..Gap::file(&file, Reason::UnknownForm)
        });
        let measured = numbers.map(|number| Measurement {
            place: Place::lines(&file, lines(number * 10, number * 10 + 2)),
            sides: Sides::head(Value::count(1)),
            rests: Rests::OnPlace,
        });
        let one: BitSet = [0].into_iter().collect();
        let head = SideCoverage::new(one.clone(), one, gaps.collect(), CLEAR);
        let outcome = judge(Claim::Value, values(measured.collect()), &on(head));
        assert_eq!(size(&outcome), Some((count, Bound::Exact)));
    });
}

// A weighed row: its unit named each gap that can hide something new.

fn weighed(findings: Vec<Finding>, gaps: Vec<Gap>) -> RowAnswers {
    RowAnswers {
        gaps,
        is_weighed: true,
        ..found(findings)
    }
}

/// A gap and a link without a target, on both sides.
fn unclear_before_too() -> Coverage {
    let side = side(
        Read::Part,
        LinkCount {
            missing: 1,
            ..CLEAR
        },
    );
    Coverage::new(side.clone(), BaseCoverage::Known(vec![side]), Origin::Fresh)
}

#[test]
fn what_was_unclear_before_too_is_no_news_and_never_clear() {
    for claim in [Claim::Presence, Claim::Absence] {
        let outcome = judge(
            claim,
            weighed(Vec::new(), Vec::new()),
            &unclear_before_too(),
        );
        let expected = Outcome::NoneNew {
            examined: 5,
            open: vec![gap()],
            origin: Origin::Fresh,
        };
        assert_eq!(outcome, expected);
        let fresh = place("a.rs").gap(Reason::UnknownForm);
        let named = weighed(Vec::new(), vec![fresh.clone()]);
        let Outcome::Unknown {
            why: reasons, open, ..
        } = judge(claim, named, &unclear_before_too())
        else {
            panic!("a gap that can hide something new is a doubt");
        };
        assert_eq!((reasons, open), (vec![Reason::UnknownForm], vec![fresh]));
        let doubtful = weighed(vec![finding(DOUBTFUL, Vec::new())], Vec::new());
        let dropped = judge(claim, doubtful, &unclear_before_too());
        assert_eq!(why(&dropped), [Reason::UnclearLink]);
        let whole = with_bases(vec![side(Read::All, CLEAR)]);
        assert!(is_clear(&judge(
            claim,
            weighed(Vec::new(), Vec::new()),
            &whole
        )));
    }
}

/// The coverage alone does not know what the unit could not judge.
#[test]
fn an_old_doubt_that_only_the_unit_knows_is_named_and_never_clear() {
    let old = place("a.rs").gap(Reason::UnclearLink);
    let answers = |examined| RowAnswers {
        old_gaps: vec![old.clone()],
        examined: Some(examined),
        ..weighed(Vec::new(), Vec::new())
    };
    let whole = with_bases(vec![side(Read::All, CLEAR)]);
    for examined in [0, 5] {
        let expected = Outcome::NoneNew {
            examined,
            open: vec![old.clone()],
            origin: Origin::Fresh,
        };
        let outcome = judge(Claim::Presence, answers(examined), &whole);
        assert_eq!(outcome, expected);
    }
    // Without a base nobody knows that it is old.
    let alone = Coverage::new(
        side(Read::All, CLEAR),
        BaseCoverage::Unknown(Reason::NoMergeBase),
        Origin::Fresh,
    );
    let Outcome::Unknown { open, .. } = judge(Claim::Presence, answers(5), &alone) else {
        panic!("it can be new");
    };
    assert_eq!(open, [old]);
}

/// The unit looked at each unclear link, and one that it does not name cannot change its answer.
#[test]
fn a_link_that_the_unit_ruled_out_is_no_doubt() {
    let base = BaseCoverage::Known(vec![side(Read::All, CLEAR)]);
    let coverage = Coverage::new(unlinked(), base, Origin::Fresh);
    for claim in [Claim::Presence, Claim::Absence] {
        let of = |findings| judge(claim, weighed(findings, Vec::new()), &coverage);
        assert!(is_clear(&of(Vec::new())));
        let one = of(vec![finding(CLEAR, vec![BaseMatch::NotThere])]);
        assert_eq!(size(&one), Some((1, Bound::Exact)));
        assert!(!is_clear(&judge(claim, silent(), &coverage)));
    }
}

/// "Nothing new" names what was unclear. A loss without a name is no old one.
#[test]
fn a_weighed_row_with_a_file_that_nobody_names_is_unknown() {
    let expected: BitSet = [0, 1].into_iter().collect();
    let read = [0].into_iter().collect();
    let head = SideCoverage::new(expected, read, Vec::new(), CLEAR);
    let base = BaseCoverage::Known(vec![side(Read::All, CLEAR)]);
    let coverage = Coverage::new(head, base, Origin::Fresh);
    let outcome = judge(Claim::Presence, weighed(Vec::new(), Vec::new()), &coverage);
    assert_eq!(why(&outcome), [Reason::PartUnread]);
}

/// Each gap of the coverage is looked up beside those of the unit.
#[test]
fn many_gaps_on_both_sides_are_joined_by_a_search_for_each() {
    assert_linear(1_000, |count| {
        let gaps = |name: &str| -> Vec<Gap> {
            let all =
                (0..count).map(|at| place(&format!("{name}{at}.rs")).gap(Reason::UnknownForm));
            all.collect()
        };
        let answers = RowAnswers {
            old_gaps: gaps("a"),
            ..weighed(vec![finding(CLEAR, vec![BaseMatch::NotThere])], Vec::new())
        };
        let head = SideCoverage::new(BitSet::default(), BitSet::default(), gaps("b"), CLEAR);
        let bases = BaseCoverage::Known(vec![side(Read::All, CLEAR)]);
        let coverage = Coverage::new(head, bases, Origin::Fresh);
        let Outcome::Found { open, .. } = judge(Claim::Presence, answers, &coverage) else {
            panic!("a proven finding stands");
        };
        assert_eq!(open.len(), 2 * count);
    });
}

#[test]
fn a_weighed_finding_stands_beside_the_gaps() {
    for claim in [Claim::Presence, Claim::Absence] {
        let of = |partner| {
            let one = weighed(vec![finding(CLEAR, vec![partner])], Vec::new());
            let Outcome::Found {
                rows, bound, open, ..
            } = judge(claim, one, &unclear_before_too())
            else {
                panic!("a proven finding stands");
            };
            assert_eq!((bound, open), (Bound::AtLeast, vec![gap()]));
            rows[0].1.clone()
        };
        assert_eq!(of(BaseMatch::NotThere), Newness::New);
        assert_eq!(of(BaseMatch::There), Newness::Old);
        assert_eq!(of(BaseMatch::NotKnown(gap())), Newness::NotKnown(gap()));
    }
}

#[test]
fn without_a_base_nobody_can_weigh() {
    let side = || side(Read::Part, CLEAR);
    let without = [
        BaseCoverage::NotNeeded,
        BaseCoverage::Unknown(Reason::NoMergeBase),
        BaseCoverage::Known(Vec::new()),
    ];
    for bases in without {
        let coverage = Coverage::new(side(), bases, Origin::Fresh);
        let outcome = judge(Claim::Presence, weighed(Vec::new(), Vec::new()), &coverage);
        assert_eq!(why(&outcome), [Reason::TooLarge]);
    }
    let fault = |is_weighed| RowAnswers {
        base_fault: Some(Reason::WorkLimit),
        is_weighed,
        ..found(Vec::new())
    };
    let of = |is_weighed| judge(Claim::Presence, fault(is_weighed), &unclear_before_too());
    assert!(matches!(of(true), Outcome::Unknown { .. }));
    assert_eq!(of(true), of(false));
}

/// Nobody asked a question yet, so a file that was not read leaves no doubt.
#[test]
fn a_row_that_waits_for_the_project_names_that_alone() {
    let waits = Gap::whole(Reason::NothingDeclared);
    let answers = RowAnswers {
        gaps: vec![waits.clone(), gap()],
        ..RowAnswers::default()
    };
    let outcome = judge(Claim::Presence, answers, &unclear_before_too());
    let Outcome::Unknown { why, open, .. } = outcome else {
        panic!("it has no answer");
    };
    assert_eq!((why, open), (vec![Reason::NothingDeclared], vec![waits]));
}

#[test]
fn a_link_ruled_out_on_either_side_leaves_no_doubt() {
    let both = Coverage::new(
        unlinked(),
        BaseCoverage::Known(vec![unlinked()]),
        Origin::Fresh,
    );
    let known = weighed(Vec::new(), Vec::new());
    let result = compare(Claim::Absence, known.clone(), &both);
    assert!(is_clear(&result), "{result:?}");
    let doubt = weighed(Vec::new(), vec![place("a.rs").gap(Reason::UnclearLink)]);
    assert!(matches!(
        compare(Claim::Absence, doubt, &both),
        Outcome::Unknown { .. }
    ));
    let missing = with_bases(vec![side(Read::Part, CLEAR)]);
    assert!(!is_clear(&compare(Claim::Absence, known, &missing)));
    assert!(!is_clear(&compare(
        Claim::Absence,
        found(Vec::new()),
        &both
    )));
}
