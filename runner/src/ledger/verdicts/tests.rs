//! What marks do to a level.

use super::*;
use crate::fixture::Fixture;

const ROW: MeasureId = MeasureId("near-copies");

fn mark(key: usize, by: Marker, verdict: Verdict) -> Mark {
    Mark {
        row: ROW.0.to_owned(),
        key: FindingKey(key.to_string()),
        tree: "t".to_owned(),
        by,
        verdict,
        session: None,
        at: 1,
    }
}

fn many(count: usize, by: Marker, verdict: Verdict) -> Vec<Mark> {
    (0..count).map(|key| mark(key, by, verdict)).collect()
}

#[test]
fn a_medium_row_falls_when_most_of_20_findings_were_not_useful() {
    let after = |marks: &[Mark]| level(ROW, Level::Medium, marks);
    let mut marks = many(20, Marker::Reviewer, Verdict::Useless);
    assert_eq!(after(&marks[..19]), Level::Medium);
    assert_eq!(after(&marks), Level::Weak);
    // Half of them useful is enough.
    marks.extend(many(9, Marker::Reviewer, Verdict::Useful));
    assert_eq!(after(&marks), Level::Weak);
    marks.extend(many(10, Marker::Reviewer, Verdict::Useful));
    assert_eq!(after(&marks), Level::Medium);
    // The owner has the last word, also before the reviewer.
    marks.splice(0..0, [mark(0, Marker::Owner, Verdict::Wrong)]);
    assert_eq!(after(&marks), Level::Weak);
    // One finding that is marked often is one.
    let often = vec![mark(1, Marker::Owner, Verdict::Wrong); 50];
    assert_eq!(after(&often), Level::Medium);
    assert_eq!(
        level(MeasureId("other"), Level::Medium, &marks),
        Level::Medium
    );
}

#[test]
fn the_mark_of_the_author_never_moves_a_level() {
    for verdict in [Verdict::Useful, Verdict::Useless, Verdict::Wrong] {
        let authors = many(100, Marker::Author, verdict);
        for before in [Level::Off, Level::Weak, Level::Medium, Level::Strong] {
            assert_eq!(level(ROW, before, &authors), before);
        }
        let mut both = many(20, Marker::Reviewer, Verdict::Wrong);
        both.extend(authors);
        assert_eq!(level(ROW, Level::Medium, &both), Level::Weak);
    }
}

#[test]
fn marks_lift_no_level() {
    let useful = many(100, Marker::Owner, Verdict::Useful);
    assert_eq!(level(ROW, Level::Weak, &useful), Level::Weak);
}

#[test]
fn all_marks_come_back() {
    let fixture = Fixture::new("marks_ledger");
    let marks = many(3, Marker::Owner, Verdict::Useful);
    add(fixture.root(), &marks).unwrap();
    add(fixture.root(), &marks).unwrap();
    assert_eq!(
        read(fixture.root()).unwrap(),
        [&marks[..], &marks[..]].concat()
    );
}
