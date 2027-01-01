//! Recovery targets and the intersection guaranteed by fixed membership.
use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Catalog, Crossing, RunWhen, run};

const QUEUE: &str = "queue-drain-time";
const QUORUM: &str = "quorum-overlap";
const DRAIN: &str = "[[queue]]\nname='mail'\nversion=1\nsource='example'\nworkers=4\nper_worker_per_second=100\nactive_fraction=0.5\narrivals_per_second=100\noutage_seconds=600\nrecovery_seconds=600\n";
const READ: &str = "[[quorum]]\nname='stock'\nversion=1\nsource='example'\nreplicas=3\nread=2\nwrite=2\nmembership='A'\nread_membership='A'\nwrite_membership='A'\nfresh_reads=true\n";

fn value(id: &str, text: &str, name: &str, want: f64, crossing: Crossing) -> String {
    let result = judged(id, &[("harness/declared.toml", text)], Some(&[]));
    let Outcome::Found { rows, open, .. } = result.outcome else {
        panic!("{:?}", result.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), 1);
    let f = &rows[0].0;
    assert_eq!(f.place.name.as_deref(), Some(name));
    assert!(
        (f.sides.head.amount.as_number().unwrap() - want).abs() < 1e-8,
        "{f:?}"
    );
    assert_eq!(result.crossings, [crossing]);
    f.text.clone()
}
fn uncertain(id: &str, text: &str) {
    let out = judged(id, &[("harness/declared.toml", text)], Some(&[])).outcome;
    assert!(
        matches!(&out,Outcome::Unknown{why,..} if why.contains(&Reason::UnknownForm)||why.contains(&Reason::NothingDeclared)),
        "{out:?}"
    );
}

#[test]
fn the_recovery_target_is_inclusive_and_each_queue_has_its_own() {
    let note = value(QUEUE, DRAIN, "mail seconds", 600., Crossing::Within);
    assert!(note.contains("200") && note.contains("100"), "{note}");
    value(
        QUEUE,
        &DRAIN.replace("recovery_seconds=600", "recovery_seconds=599"),
        "mail seconds",
        600.,
        Crossing::Beyond,
    );
    value(
        QUEUE,
        &DRAIN.replace("outage_seconds=600", "backlog=250"),
        "mail seconds",
        2.5,
        Crossing::Within,
    );
}
#[test]
fn a_positive_queue_never_empties_at_or_above_capacity() {
    for arrival in [200, 201] {
        let text = DRAIN.replace(
            "arrivals_per_second=100",
            &format!("arrivals_per_second={arrival}"),
        );
        let note = value(QUEUE, &text, "mail never drains", 1., Crossing::Beyond);
        assert!(note.contains("never"), "{note}");
        value(
            QUEUE,
            &text.replace("outage_seconds=600", "backlog=0"),
            "mail seconds",
            0.,
            Crossing::Within,
        );
    }
}
#[test]
fn a_time_in_the_wrong_unit_or_an_unknown_rate_is_not_a_promise() {
    for bad in [
        DRAIN.replace("outage_seconds", "outage_minutes"),
        DRAIN.replace("recovery_seconds=600", ""),
        DRAIN.replace("0.5", "1.1"),
        DRAIN.replace("0.5", "nan"),
        DRAIN.replace("version=1", "version=2"),
        DRAIN.to_owned() + "backlog=12\n",
        DRAIN.repeat(2),
    ] {
        uncertain(QUEUE, &bad);
    }
}
#[test]
fn an_intersection_alone_does_not_prove_freshness() {
    value(QUORUM, READ, "stock replicas", 1., Crossing::Within);
    let touching = READ.replace("read=2", "read=1");
    value(QUORUM, &touching, "stock replicas", 0., Crossing::Beyond);
    let disjoint = touching.replace("write=2", "write=1");
    value(QUORUM, &disjoint, "stock replicas", 0., Crossing::Beyond);
    value(
        QUORUM,
        &disjoint.replace("fresh_reads=true", "fresh_reads=false"),
        "stock replicas",
        0.,
        Crossing::NoMark,
    );
}
#[test]
fn reject_stale_membership_and_impossible_quorums() {
    for bad in [
        READ.replace("read_membership='A'", "read_membership='B'"),
        READ.replace("read=2", "read=0"),
        READ.replace("write=2", "write=4"),
        READ.replace("replicas=3", "replicas=0"),
        READ.repeat(2),
    ] {
        uncertain(QUORUM, &bad);
    }
}
#[test]
fn both_models_are_opt_in() {
    let c = Catalog::load().unwrap();
    for id in [QUEUE, QUORUM] {
        let row = c.find(id).unwrap();
        assert!(!run::is_due(row, RunWhen::Verify));
        assert!(run::is_due(row, RunWhen::Schedule));
    }
}
#[test]
fn separate_recovery_limits_apply_to_the_named_queues() {
    let both = DRAIN.to_owned()
        + &DRAIN
            .replace("mail", "tasks")
            .replace("recovery_seconds=600", "recovery_seconds=599");
    let r = judged(QUEUE, &[("harness/declared.toml", &both)], Some(&[]));
    let Outcome::Found { rows, .. } = r.outcome else {
        panic!("{:?}", r.outcome)
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(r.crossings, [Crossing::Within, Crossing::Beyond]);
}
#[test]
fn a_change_cannot_relax_an_existing_target() {
    let old = DRAIN.replace("recovery_seconds=600", "recovery_seconds=599");
    let r = judged(
        QUEUE,
        &[("harness/declared.toml", DRAIN)],
        Some(&[("harness/declared.toml", &old)]),
    );
    assert_eq!(r.crossings, [Crossing::Beyond]);
}

#[test]
fn current_capacity_and_membership_are_checked_against_existing_promises() {
    let path = "harness/declared.toml";
    let reduced = DRAIN
        .replace("workers=4", "workers=1")
        .replace("recovery_seconds=600", "recovery_seconds=9999");
    let r = judged(QUEUE, &[(path, &reduced)], Some(&[(path, DRAIN)]));
    assert_eq!(r.crossings, [Crossing::Beyond]);
    let disjoint = READ
        .replace("read=2", "read=1")
        .replace("fresh_reads=true", "fresh_reads=false");
    let quorum = judged(QUORUM, &[(path, &disjoint)], Some(&[(path, READ)]));
    assert_eq!(quorum.crossings, [Crossing::Beyond]);
}

#[test]
fn fractional_capacity_can_land_exactly_on_the_target() {
    let text = DRAIN
        .replace("workers=4", "workers=1")
        .replace("0.5", "0.29")
        .replace("arrivals_per_second=100", "arrivals_per_second=28")
        .replace("outage_seconds=600", "backlog=600");
    value(QUEUE, &text, "mail seconds", 600., Crossing::Within);
}
