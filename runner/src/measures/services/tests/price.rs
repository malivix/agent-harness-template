//! Arithmetic on synthetic price declarations. No external actions.
use super::{Amount, Crossing, Outcome, PATH, judged};
const ROW: &str = "worst-case-bill";
const ONCE: &str = "[[service]]\nname='a'\nentry=true\ncalls=[{to='b',tries=1,multiplicity=1}]\n[[service]]\nname='b'\nprice={currency='XYZ',unit='call',micros=7}\n";
fn check(head: &str, values: &[(&str, u64, Crossing)]) {
    let got = judged(ROW, &[(PATH, head)], Some(&[(PATH, ONCE)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), values.len());
    for (name, amount, mark) in values {
        let ((f, _), crossing) = rows
            .iter()
            .zip(&got.crossings)
            .find(|((r, _), _)| r.place.name.as_deref() == Some(*name))
            .unwrap_or_else(|| panic!("{got:?}"));
        assert_eq!(f.sides.head.amount, Amount::Count(*amount));
        assert_eq!(crossing, mark);
    }
}
#[test]
fn bound_counts_all_attempts_in_every_iteration() {
    let looped = ONCE
        .replace("multiplicity=1", "multiplicity=3")
        .replace("tries=1", "tries=2");
    check(
        &looped,
        &[
            ("a XYZ micros", 42, Crossing::Beyond),
            ("a XYZ unbounded", 0, Crossing::Within),
        ],
    );
    let capped = format!("{looped}retry_budget=1\n");
    check(
        &capped,
        &[
            ("a XYZ micros", 28, Crossing::Beyond),
            ("a XYZ unbounded", 0, Crossing::Within),
        ],
    );
}
#[test]
fn only_an_explicit_unbounded_loop_with_a_positive_price_loses_the_bound() {
    let infinite = ONCE.replace("multiplicity=1", "multiplicity='unbounded'");
    check(&infinite, &[("a XYZ unbounded", 1, Crossing::Beyond)]);
    check(
        &infinite.replace("micros=7", "micros=0"),
        &[
            ("a XYZ micros", 0, Crossing::Within),
            ("a XYZ unbounded", 0, Crossing::Within),
        ],
    );
}
#[test]
fn a_missing_price_unit_unknown_bound_or_overflow_is_not_an_infinite_bill() {
    for s in [
        ONCE.replace("unit='call',", ""),
        ONCE.replace(",multiplicity=1", ""),
        ONCE.replace("tries=1,", ""),
        ONCE.replace("multiplicity=1", "multiplicity=4294967295")
            .replace("micros=7", "micros=9000000000000000000"),
    ] {
        let got = judged(ROW, &[(PATH, &s)], Some(&[(PATH, ONCE)]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}
#[test]
fn different_currencies_are_never_added() {
    let s = format!(
        "{}[[service]]\nname='c'\nprice={{currency='ABC',unit='call',micros=50}}\n",
        ONCE.replace(
            "multiplicity=1}",
            "multiplicity=1},{to='c',multiplicity=1,tries=1}"
        )
    );
    let got = judged(ROW, &[(PATH, &s)], Some(&[(PATH, &s)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 4);
    for (name, n) in [("a ABC micros", 50), ("a XYZ micros", 7)] {
        assert!(
            rows.iter()
                .any(|(f, _)| f.place.name.as_deref() == Some(name)
                    && f.sides.head.amount == Amount::Count(n))
        );
    }
}

#[test]
fn first_declared_unbounded_charge_is_new() {
    let head = ONCE.replace("multiplicity=1", "multiplicity='unbounded'");
    let got = judged(ROW, &[(PATH, &head)], Some(&[]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn earlier_unknown_cost_is_not_absent() {
    let before = ONCE.replace(",multiplicity=1", "");
    let got = judged(ROW, &[(PATH, ONCE)], Some(&[(PATH, &before)]));
    assert_eq!(got.crossings, [Crossing::NotComparable; 2], "{got:?}");
}

#[test]
fn proven_unbounded_cost_survives_a_sibling_overflow_in_either_order() {
    let entry = "[[service]]\nname='a'\nentry=true\ncalls=[{to='b',tries=1,multiplicity='unbounded'},{to='c',tries=1,multiplicity=3}]\n";
    let b = "[[service]]\nname='b'\nprice={currency='XYZ',unit='call',micros=7}\n";
    let c =
        "[[service]]\nname='c'\nprice={currency='XYZ',unit='call',micros=9000000000000000000}\n";
    for head in [format!("{entry}{b}{c}"), format!("{entry}{c}{b}")] {
        check(&head, &[("a XYZ unbounded", 1, Crossing::Beyond)]);
    }
}

#[test]
fn an_unknown_parallel_call_cannot_erase_a_proven_unbounded_path() {
    let unlimited = "{to='b',tries=1,multiplicity='unbounded'}";
    let unknown = "{to='b',tries=1}";
    for calls in [
        format!("{unlimited},{unknown}"),
        format!("{unknown},{unlimited}"),
    ] {
        let head = ONCE.replace("{to='b',tries=1,multiplicity=1}", &calls);
        check(&head, &[("a XYZ unbounded", 1, Crossing::Beyond)]);
    }
}

#[test]
fn positive_price_beyond_an_unbounded_parent_keeps_no_limit() {
    let head=ONCE.replace("multiplicity=1","multiplicity='unbounded'").replace("price=","calls=[{to='c',tries=1,multiplicity=1}]\n[[service]]\nname='c'\nretry_budget=0\nprice=");
    check(&head, &[("a XYZ unbounded", 1, Crossing::Beyond)]);
    let retry = judged(
        "retry-amplification",
        &[(PATH, &head)],
        Some(&[(PATH, ONCE)]),
    );
    assert!(
        matches!(retry.outcome, Outcome::Unknown { .. }),
        "{retry:?}"
    );
}

#[test]
fn a_removed_price_does_not_make_another_charge_look_cheaper() {
    let old = ONCE.replace(
        "entry=true",
        "entry=true\nprice={currency='XYZ',unit='call',micros=15}",
    );
    let got = judged(ROW, &[(PATH, ONCE)], Some(&[(PATH, &old)]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn a_missing_price_in_one_currency_preserves_another_unbounded_charge() {
    let before = ONCE.replace(
        "entry=true",
        "entry=true\nprice={currency='ABC',unit='call',micros=15}",
    );
    let head = ONCE.replace("multiplicity=1", "multiplicity='unbounded'");
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &before)]));
    let Outcome::Found { open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert!(!open.is_empty(), "{got:?}");
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn a_removed_price_does_not_clear_a_proven_unbounded_total() {
    let before = ONCE.replace(
        "entry=true",
        "entry=true\nprice={currency='XYZ',unit='call',micros=15}",
    );
    let head = ONCE.replace("multiplicity=1", "multiplicity='unbounded'");
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &before)]));
    assert_eq!(got.crossings, [Crossing::Beyond], "{got:?}");
}

#[test]
fn correcting_a_currency_label_cannot_prove_an_unbounded_charge_is_new() {
    let head = ONCE.replace("multiplicity=1", "multiplicity='unbounded'");
    let before = head.replace("'XYZ'", "'xyz'");
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &before)]));
    assert_eq!(got.crossings, [Crossing::NotComparable], "{got:?}");
}

#[test]
fn an_unknown_currency_prevents_a_partial_sum_being_presented_as_complete() {
    let head = ONCE.replace(
        "entry=true",
        "entry=true\nprice={currency='?',unit='call',micros=15}",
    );
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, ONCE)]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}
