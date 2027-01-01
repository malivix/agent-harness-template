//! Cut vertices describe the declared model only.
use super::{Outcome, PATH, judged};
use crate::engine::answer::Newness;
const ROW: &str = "single-points-of-failure";
const PAIR: &str =
    "[[service]]\nname='a'\nrole='critical'\ncalls=[{to='b'}]\n[[service]]\nname='b'\n";
fn one(base: &str, head: &str, age: &Newness) {
    let got = judged(ROW, &[(PATH, head)], Some(&[(PATH, base)]));
    let Outcome::Found { rows, open, .. } = &got.outcome else {
        panic!("{got:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("b dependency"));
    assert_eq!(&rows[0].1, age);
}
fn clear(head: &str) {
    let got = judged(ROW, &[(PATH, head)], Some(&[(PATH, PAIR)]));
    assert!(matches!(got.outcome, Outcome::Clear { .. }), "{got:?}");
}
#[test]
fn one_path_breaks_at_the_middle_but_a_diamond_stays_connected() {
    let chain = format!("{PAIR}calls=[{{to='c'}},{{to='c'}},{{to='b'}}]\n[[service]]\nname='c'\n");
    one(PAIR, &chain, &Newness::New);
    one(&chain, &chain, &Newness::Old);
    let diamond = chain.replacen("to='b'", "to='d'},{to='b'", 1);
    clear(&format!(
        "{diamond}[[service]]\nname='d'\ncalls=[{{to='c'}}]\n"
    ));
}
#[test]
fn a_stateful_leaf_needs_replicas_in_more_than_one_zone() {
    let store = format!("{PAIR}stateful=true\n");
    one(PAIR, &store, &Newness::New);
    one(
        PAIR,
        &format!("{store}replicas=3\nzones=1\n"),
        &Newness::New,
    );
    clear(&format!("{store}replicas=3\nzones=2\n"));
    clear(&format!("{store}replicas=3\n"));
}
#[test]
fn optional_and_development_nodes_stay_out_of_the_model() {
    clear(&format!(
        "{}stateful=true\n",
        PAIR.replace("to='b'", "to='b',optional=true")
    ));
    clear(&format!("{PAIR}role='development'\nstateful=true\n"));
    clear(&format!(
        "{PAIR}[[service]]\nname='c'\nstateful=true\ncalls=[{{to='b'}}]\n"
    ));
}
#[test]
fn a_missing_declared_target_never_clears_a_reachable_path() {
    for s in [
        "calls=[{to='missing'}]",
        "stateful=true\nreplicas=0",
        "stateful=true\nreplicas=2\nzones=3",
    ] {
        let now = format!("{PAIR}{s}\n");
        let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, PAIR)]));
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
fn dropping_known_zone_evidence_does_not_clear_a_stateful_service() {
    let now = format!("{PAIR}stateful=true\nreplicas=3\n");
    let old = format!("{now}zones=1\n");
    let got = judged(ROW, &[(PATH, &now)], Some(&[(PATH, &old)]));
    assert!(
        matches!(
            got.outcome,
            Outcome::Unknown { .. } | Outcome::NoneNew { .. }
        ),
        "{got:?}"
    );
}
