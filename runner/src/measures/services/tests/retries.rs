//! Independent retry factors compose along a path. Common destinations sum loads.
use super::{Amount, Crossing, Outcome, PATH, judged};

const ROW: &str = "retry-amplification";
const ROUTE: &str = "[[service]]\nname='a'\nentry=true\ncalls=[{to='b',retries=3}]\n[[service]]\nname='b'\ncalls=[{to='c',tries=4}]\n[[service]]\nname='c'\ncalls=[{to='d',retries=3}]\n[[service]]\nname='d'\n";
fn amplification(head: &str, target: &str, expected: f64, mark: Crossing) {
    let base = head
        .replace("retries=3", "retries=0")
        .replace("tries=4", "tries=1");
    let got = judged(ROW, &[(PATH, head)], Some(&[(PATH, &base)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    let key = format!("a->{target} retries");
    let mut matched = rows
        .iter()
        .zip(&got.crossings)
        .filter(|((f, _), _)| f.place.name.as_deref() == Some(key.as_str()));
    let ((hit, _), actual) = matched.next().unwrap_or_else(|| panic!("{got:?}"));
    assert_eq!(hit.sides.head.amount, Amount::Number(expected));
    assert_eq!(*actual, mark);
    assert!(matched.next().is_none());
}
#[test]
fn three_retries_at_three_hops_can_cause_sixty_four_attempts() {
    amplification(ROUTE, "d", 64.0, Crossing::Beyond);
    amplification(
        &format!("{ROUTE}retry_budget=2\n"),
        "d",
        18.0,
        Crossing::Beyond,
    );
    let no_retries = ROUTE
        .replace("retries=3", "retries=0")
        .replace("tries=4", "tries=1");
    amplification(&no_retries, "d", 1.0, Crossing::Within);
}
#[test]
fn a_common_target_shares_its_retry_budget_across_all_callers() {
    let split = ROUTE.replace(
        "{to='b',retries=3}",
        "{to='b',tries=1},{to='c',tries=4,multiplicity=2}",
    );
    let capped = split.replace("name='c'", "name='c'\nretry_budget=3");
    amplification(&split, "c", 4.0, Crossing::Beyond);
    amplification(&capped, "c", 2.0, Crossing::Beyond);
}
#[test]
fn cycles_leave_separate_known_results() {
    for suffix in ["calls=[{to='c',tries=1}]", "calls=[{to='d',tries=2}]"] {
        let head = format!("{ROUTE}{suffix}\n");
        let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, ROUTE)]));
        let Outcome::Found { rows, open, .. } = &got.outcome else {
            panic!("{got:?}")
        };
        assert!(
            rows.iter()
                .any(|(f, _)| f.place.name.as_deref() == Some("a->b retries"))
        );
        assert!(
            rows.iter()
                .all(|(f, _)| f.place.name.as_deref() != Some("a->d retries"))
        );
        assert!(open.iter().any(|gap| gap.lines.is_some()));
    }
}
#[test]
fn missing_overflowing_or_conflicting_attempts_cannot_prove_a_value() {
    for head in [
        ROUTE.replace(",retries=3", ""),
        ROUTE.replace("retries=3", "tries=4,retries=1"),
        ROUTE.replace("retries=3", "tries=0"),
        ROUTE.replace("retries=3", "retries=4294967295"),
    ] {
        let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, ROUTE)]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}

#[test]
fn separate_entries_do_not_multiply_each_others_load() {
    let second = format!("{ROUTE}[[service]]\nname='e'\nentry=true\ncalls=[{{to='d',tries=1}}]\n");
    amplification(&second, "d", 64.0, Crossing::Beyond);
    let got = judged(ROW, &[(PATH, &second)], Some(&[(PATH, &second)]));
    let Outcome::Found { rows, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert!(
        rows.iter()
            .any(|(f, _)| f.place.name.as_deref() == Some("e->d retries")
                && f.sides.head.amount == Amount::Number(1.0))
    );
}

#[test]
fn an_entry_must_be_named_before_assigning_load() {
    let now = ROUTE.replace("entry=true", "");
    let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, ROUTE)]));
    assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
}

#[test]
fn an_excessive_product_cannot_be_reported_as_a_small_ratio() {
    let now = ROUTE.replace("retries=3", "tries=4294967295");
    let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, ROUTE)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert!(
        rows.iter()
            .all(|(f, _)| f.place.name.as_deref() != Some("a->d retries"))
    );
    assert!(open.iter().any(|gap| gap.lines.is_some()));
}

#[test]
fn a_small_work_allowance_stops_expansion_before_the_pair_limit() {
    use crate::engine::answer::Reason;
    use std::fmt::Write as _;
    let mut model = String::new();
    for n in 0..200 {
        writeln!(model, "[[service]]\nname='s{n}'\nentry=true").unwrap();
        if n > 0 {
            writeln!(model, "calls=[{{to='s{}',tries=1}}]", n - 1).unwrap();
        }
    }
    let files = [(PATH, model.as_str())];
    let got = judged(ROW, &files, Some(&files));
    let Outcome::Unknown { why, .. } = got.outcome else {
        panic!("oversized pair report was accepted")
    };
    assert!(why.contains(&Reason::WorkLimit), "{why:?}");
}
