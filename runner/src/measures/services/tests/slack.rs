//! Compare the same named call at each revision.
use super::{Amount, Crossing, Outcome, PATH, judged};

const ROW: &str = "time-budget-inversion";
const EXACT: &str = "timeout_ms=2500,tries=2,wait_ms=0";
const BAD: &str = "timeout_ms=3000,tries=3,wait_ms=0";
fn source(call: &str) -> String {
    format!(
        "[[service]]\nname='a'\ndeadline_ms=5000\ncalls=[{{to='b',{call}}}]\n[[service]]\nname='b'\n"
    )
}
fn compare(before: &str, head: &str, slack: i32, mark: Crossing) {
    let now = source(head);
    let old = source(before);
    let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, &old)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(hit.place.name.as_deref(), Some("a->b slack ms"));
    assert_eq!(hit.sides.head.amount, Amount::Number(f64::from(slack)));
    assert_eq!(got.crossings, [mark]);
}

#[test]
fn only_a_new_shortfall_crosses_zero() {
    compare(EXACT, BAD, -4000, Crossing::Beyond);
    compare(BAD, BAD, -4000, Crossing::Within);
    compare(BAD, EXACT, 0, Crossing::Within);
    compare(
        EXACT,
        "timeout_ms=2499,tries=2,wait_ms=3",
        -1,
        Crossing::Beyond,
    );
    compare(EXACT, "timeout_ms=1000,tries=1", 4000, Crossing::Within);
    compare(
        EXACT,
        &format!("{BAD},shared_deadline=true"),
        0,
        Crossing::Within,
    );
}

#[test]
fn missing_wait_or_ambiguous_link_never_proves_a_shortfall() {
    for call in [
        "timeout_ms=3000,tries=3",
        "timeout_ms=0,tries=1",
        "timeout_ms=1,tries=0",
        "timeout_ms=9000000000000000000,tries=3,wait_ms=20",
        "timeout_ms=1,tries=1},{to='b',timeout_ms=9000,tries=1",
    ] {
        let now = source(call);
        let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, &source(EXACT))]));
        assert!(
            matches!(
                got.outcome,
                Outcome::Unknown { .. } | Outcome::NoneNew { .. }
            ),
            "{got:?}"
        );
    }
}
#[test]
fn asynchronous_messages_do_not_spend_wait_time() {
    let head = source(&format!("{BAD},asynchronous=true"));
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &source(EXACT))]));
    assert!(matches!(got.outcome, Outcome::NotHere), "{got:?}");
}

#[test]
fn one_unknown_destination_cannot_hide_a_different_overrun() {
    let head = source(&format!("{BAD}}},{{to='absent',tries=1"));
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &source(EXACT))]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(got.crossings, [Crossing::Beyond]);
}

#[test]
fn a_missing_earlier_wait_is_not_proof_of_a_new_inversion() {
    let base = source("timeout_ms=3000,tries=3");
    let got = judged(ROW, &[(PATH, &source(BAD))], Some(&[(PATH, &base)]));
    assert_eq!(got.crossings, [Crossing::NotComparable]);
}

#[test]
fn a_new_waiting_pair_can_already_exceed_the_allowance() {
    compare(
        &format!("{EXACT},asynchronous=true"),
        BAD,
        -4000,
        Crossing::Beyond,
    );
}

#[test]
fn retry_counts_exclude_the_initial_attempt() {
    compare(
        EXACT,
        "timeout_ms=3000,retries=2,wait_ms=0",
        -4000,
        Crossing::Beyond,
    );
    for call in [
        "timeout_ms=3000,tries=3,retries=1,wait_ms=0",
        "timeout_ms=3000,tries=3,wait_ms=0,multiplicity=2",
    ] {
        let got = judged(
            ROW,
            &[(PATH, &source(call))],
            Some(&[(PATH, &source(EXACT))]),
        );
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}
