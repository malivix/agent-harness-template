//! Availability is a model of distinct required services, not measured uptime.
use super::{Amount, Crossing, Outcome, PATH, judged};
const ROW: &str = "availability-bound";
const PAIR: &str = "[[service]]\nname='a'\nentry=true\navailability=0.999\ncalls=[{to='b'}]\n[[service]]\nname='b'\navailability=0.999\n";
const TARGET: &str = "[[limit]]\nrow='availability-bound'\nplace='a'\nunit='share'\nvalue=0.999\n";

fn check(base: &str, head: &str, expected: f64, mark: Crossing) {
    let got = judged(ROW, &[(PATH, head)], Some(&[(PATH, base)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    let hit = &rows[0].0;
    assert_eq!(hit.place.name.as_deref(), Some("a availability"));
    let Amount::Number(n) = hit.sides.head.amount else {
        panic!("{got:?}")
    };
    assert!((n - expected).abs() < 1e-12, "{got:?}");
    assert_eq!(got.crossings, [mark]);
}

#[test]
fn the_previous_service_goal_still_applies_after_a_change() {
    let base = format!("{PAIR}{TARGET}");
    check(&base, &base, 0.998_001, Crossing::Beyond);
    let changed = format!("{PAIR}{}", TARGET.replace("0.999", "0.1"));
    check(&base, &changed, 0.998_001, Crossing::Beyond);
    let optional = base.replace("to='b'", "to='b',optional=true");
    check(&base, &optional, 0.999, Crossing::Within);
}
#[test]
fn a_shared_dependency_is_counted_once_even_in_a_cycle() {
    let services = PAIR.replace("{to='b'}", "{to='b'},{to='c'}");
    let head = format!(
        "{services}calls=[{{to='c'}}]\n[[service]]\nname='c'\navailability=0.95\ncalls=[{{to='a'}}]\n{TARGET}"
    );
    check(&head, &head, 0.998_001 * 0.95, Crossing::Beyond);
}
#[test]
fn replicas_require_an_explicit_failure_assumption() {
    let base = format!("{PAIR}{TARGET}");
    let independent = format!("{PAIR}replicas=2\nindependent_replicas=true\n{TARGET}");
    check(&base, &independent, 0.999 * 0.999_999, Crossing::Beyond);
    let shared = independent.replace("independent_replicas=true", "independent_replicas=false");
    check(&base, &shared, 0.998_001, Crossing::Beyond);
    for model in [
        format!("{PAIR}replicas=2\n{TARGET}"),
        PAIR.replace("availability=0.999", ""),
        format!("{PAIR}replicas=0\n{TARGET}"),
        format!("{PAIR}{}", TARGET.replace("'share'", "'s'")),
    ] {
        let got = judged(ROW, &[(PATH, &model)], Some(&[(PATH, &model)]));
        assert!(matches!(got.outcome, Outcome::Unknown { .. }), "{got:?}");
    }
}
#[test]
fn a_new_required_service_without_a_goal_prompts_a_question() {
    let old = PAIR.replace("to='b'", "to='b',optional=true");
    let got = judged(ROW, &[(PATH, PAIR)], Some(&[(PATH, &old)]));
    let Outcome::Found { rows, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert!(rows[0].0.text.contains("required"));
    assert_eq!(got.crossings, [Crossing::NoMark]);
}

#[test]
fn rounding_does_not_decide_a_close_target() {
    let equal = format!("{PAIR}{TARGET}")
        .replace("0.999", "0.7")
        .replace("value=0.7", "value=0.49");
    let small = format!("{PAIR}replicas=6\nindependent_replicas=true\n{TARGET}");
    for model in [equal, small] {
        let got = judged(ROW, &[(PATH, &model)], Some(&[(PATH, &model)]));
        assert_eq!(got.crossings, [Crossing::NotComparable], "{got:?}");
    }
}

#[test]
fn removing_an_entry_does_not_silently_drop_its_goal() {
    let old = format!("{PAIR}{TARGET}");
    let head = old
        .replace("entry=true", "entry=false")
        .replace("name='b'", "name='b'\nentry=true");
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &old)]));
    let Outcome::Found { open, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.len(), 1);
}

#[test]
fn an_unresolved_service_leaves_other_entries_visible() {
    let head = format!(
        "{PAIR}[[service]]\nname='other'\nentry=true\ncalls=[{{to='missing'}}]\navailability=0.9\n{TARGET}"
    );
    let got = judged(ROW, &[(PATH, &head)], Some(&[(PATH, &head)]));
    let Outcome::Found { rows, open, .. } = got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(rows.len(), 1);
    assert_eq!(got.crossings, [Crossing::Beyond]);
}

#[test]
fn rounding_does_not_invent_a_decline_below_a_known_goal() {
    use crate::engine::answer::{Comparison, Direction};
    let threshold = TARGET.replace("0.999", "0.5");
    let old = format!("[[service]]\nname='a'\nentry=true\navailability=0.49\n{threshold}");
    let head = format!("{}{threshold}", PAIR.replace("0.999", "0.7"));
    for (before, after) in [(&old, &head), (&head, &old)] {
        let got = judged(ROW, &[(PATH, after)], Some(&[(PATH, before)]));
        let Outcome::Found { rows, .. } = &got.outcome else {
            panic!("{got:?}")
        };
        assert_eq!(got.crossings, [Crossing::Beyond]);
        assert_eq!(
            rows[0].0.sides.compare(Direction::Below),
            Comparison::NotComparable
        );
    }
}
