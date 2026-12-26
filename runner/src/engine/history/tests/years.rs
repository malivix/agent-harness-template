//! Which commits belong to a year, also when a clock was wrong.

use super::super::super::facts::ObjectId;
use super::super::repository::Dated;
use super::super::{DAY, MOST, YEAR, span};
use super::*;

const NOW: i64 = 1_800_000_000;

fn dated(times: &[i64]) -> Vec<Dated> {
    let id = ObjectId::from_bytes(&[1; 20]).unwrap();
    times.iter().map(|&time| Dated { id, time }).collect()
}

#[test]
fn a_wrong_time_hides_no_other_commit() {
    let (old, far) = (NOW - YEAR - DAY, NOW + 90 * YEAR);
    let in_scope = |times: &[i64]| {
        let (count, _, has_all) = span(&dated(times), NOW);
        assert!(has_all);
        count
    };
    assert_eq!(in_scope(&[NOW, NOW - DAY, old]), 2);
    // The year ends with the newest commit, and not today.
    assert_eq!(in_scope(&[old, old - DAY, old - 2 * YEAR]), 2);
    assert_eq!(in_scope(&[far, NOW, NOW - DAY, old]), 3);
    assert_eq!(in_scope(&[NOW, NOW - DAY, old, far, old]), 2);
    // The first one and the third one were made after those behind them.
    assert_eq!(in_scope(&[0, NOW, 0, NOW - DAY, old]), 4);
    // Today is wrong.
    assert_eq!(in_scope(&[far, far - DAY, NOW + 9 * DAY]), 2);
    assert_eq!(in_scope(&[]), 0);
}

#[test]
fn a_year_with_too_many_commits_is_not_complete() {
    let mut times = vec![NOW; MOST];
    assert_eq!(span(&dated(&times), NOW), (MOST, NOW - YEAR, false));
    times[MOST - 1] = NOW - YEAR - 1;
    assert_eq!(span(&dated(&times), NOW), (MOST - 1, NOW - YEAR, true));
    times.pop();
    assert_eq!(span(&dated(&times), NOW), (MOST - 1, NOW - YEAR, true));
}

#[test]
fn a_head_from_the_future_keeps_the_year() {
    let fixture = Fixture::new("history_future");
    let head = full_repository(&fixture);
    let before = fresh_year(fixture.root(), &head);
    let text = fixture.git(&["cat-file", "commit", &head]);
    let parent = format!("parent {head}\nauthor");
    let (tree, rest) = text.split_once("\nparent ").unwrap();
    let (_, rest) = rest.split_once("\nauthor").unwrap();
    let late = format!("{tree}\n{parent}{rest}").replace("1767225600", "4102444800");
    let late = add_commit(&fixture, &late);
    let found = fresh_year(fixture.root(), &late);
    assert_eq!(found.commits[1..], before.commits);
    assert_eq!(found.reaches_back_to, before.reaches_back_to);
    assert!(found.complete);
}
