//! Valid option tuples and the subset involving a changed option.
use crate::engine::answer::{Amount, Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Catalog, Crossing, RunWhen, run};

const GENERAL: &str = "t-way-coverage";
const PAIRS: &str = "option-pair-coverage";
const PATH: &str = "harness/declared.toml";
const FLOW: &str = ".github/workflows/test.yml";
const BASE: &str = "[[combinations]]\nname='build'\nsource='test log'\nversion=1\noptions={a=['off','on'], b=['off','on'], c=['off','on']}\n";
const TWO: &str = "completed=[{a='on',b='on',c='on'}, {a='off',b='off',c='off'}]\n";
const FOUR: &str = "completed=[{a='on',b='on',c='on'}, {a='off',b='off',c='off'}, {a='on',b='on',c='off'}, {a='off',b='off',c='on'}]\n";
const CI: &str = "jobs:\n  suite:\n    strategy:\n      matrix:\n        a: ['off', 'on']\n        b: ['off', 'on']\n        c: ['off', 'on']\n";
fn share(id: &str, text: &str, old: &str, want: (u64, u64), crossing: Crossing) -> String {
    let r = judged(
        id,
        &[(PATH, text), (FLOW, CI)],
        Some(&[(PATH, old), (FLOW, CI)]),
    );
    let Outcome::Found { rows, open, .. } = r.outcome else {
        panic!("{:?}", r.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    let [(f, _)] = rows.as_slice() else {
        panic!("{rows:?}")
    };
    assert_eq!(
        f.sides.head.amount,
        Amount::Share {
            part: want.0,
            whole: want.1
        },
        "{f:?}"
    );
    assert_eq!(r.crossings, [crossing]);
    f.text.clone()
}
fn unknown(id: &str, text: &str, flow: &str) {
    let out = judged(id, &[(PATH, text), (FLOW, flow)], Some(&[])).outcome;
    assert!(
        matches!(&out,Outcome::Unknown{why,..} if !why.contains(&Reason::NotBuilt)),
        "{out:?}"
    );
}
#[test]
fn repeated_tests_cannot_fill_a_missing_pair() {
    let t = BASE.to_owned() + TWO;
    let note = share(GENERAL, &t, "", (6, 12), Crossing::Beyond);
    assert!(note.contains("a=") && note.contains("b="), "{note}");
    let more = t.replace("completed=[", "completed=[{a='on',b='on',c='on'},");
    share(GENERAL, &more, "", (6, 12), Crossing::Beyond);
}
#[test]
fn a_constraint_can_remove_a_tuple_for_a_different_pair() {
    let rules =
        "exclude=[{a='on',c='off'}, {a='off',c='on'}, {b='off',c='on'}, {b='on',c='off'}]\n";
    share(
        GENERAL,
        &(BASE.to_owned() + rules + TWO),
        "",
        (6, 6),
        Crossing::Within,
    );
}
#[test]
fn only_new_or_changed_options_contribute_to_the_second_result() {
    let old = BASE.replace(", c=['off','on']", "");
    let t = BASE.to_owned() + FOUR;
    share(PAIRS, &t, &old, (8, 8), Crossing::Within);
    share(GENERAL, &t, &old, (10, 12), Crossing::Beyond);
    let renamed = BASE.replace("c=['off','on']", "c=['off','yes']");
    share(
        PAIRS,
        &(BASE.to_owned() + TWO),
        &renamed,
        (4, 8),
        Crossing::Beyond,
    );
    let out = judged(PAIRS, &[(PATH, &old)], Some(&[(PATH, &t)])).outcome;
    assert!(
        matches!(out, Outcome::NotHere | Outcome::Clear { .. }),
        "{out:?}"
    );
}
#[test]
fn triples_are_compared_only_with_the_same_strength() {
    let h = BASE.to_owned() + "strength=3\n";
    share(
        GENERAL,
        &(h.clone() + TWO),
        &(h.clone() + FOUR),
        (2, 8),
        Crossing::Beyond,
    );
    share(
        GENERAL,
        &(h.clone() + FOUR),
        &(h + TWO),
        (4, 8),
        Crossing::Within,
    );
}
#[test]
fn workflow_axes_are_not_evidence_that_each_test_ran() {
    let ci = BASE.to_owned() + "workflow='.github/workflows/test.yml'\njob='suite'\n";
    share(GENERAL, &ci, "", (0, 12), Crossing::Beyond);
    share(GENERAL, &(ci.clone() + TWO), "", (6, 12), Crossing::Beyond);
    unknown(
        GENERAL,
        &(ci.clone() + TWO),
        &(CI.to_owned() + "        exclude:\n          - a: 'on'\n            b: 'on'\n"),
    );
    unknown(GENERAL, &(ci.clone() + TWO), "");
    unknown(
        GENERAL,
        &(ci + TWO),
        &CI.replace("a: ['off', 'on']", "a: ['off']"),
    );
}
#[test]
fn unsupported_or_contradictory_inputs_stay_open() {
    for text in [
        BASE.replace("a=['off','on']", "a=['off','off']"),
        BASE.to_owned() + "strength=4\n",
        BASE.to_owned() + "exclude=[{a='off'}, {a='on'}]\n",
        BASE.to_owned() + "completed=[{a='on'}]\n",
        BASE.to_owned() + &TWO.replace("b='off'", "b='missing'"),
        BASE.to_owned() + "exclude=[{a='on'}]\n" + TWO,
        BASE.repeat(2),
    ] {
        unknown(GENERAL, &text, "");
    }
}
#[test]
fn these_checks_stay_optional() {
    let cat = Catalog::load().unwrap();
    for id in [GENERAL, PAIRS] {
        let r = cat.find(id).unwrap();
        assert!(!run::is_due(r, RunWhen::Verify));
        assert!(run::is_due(r, RunWhen::Schedule));
    }
}

#[test]
fn absolute_coverage_is_available_without_a_comparison_base() {
    let t = BASE.to_owned() + TWO;
    let r = judged(GENERAL, &[(PATH, &t)], None);
    assert_eq!(r.crossings, [Crossing::Beyond], "{:?}", r.outcome);
    let changed = judged(PAIRS, &[(PATH, &t)], None);
    assert!(
        matches!(changed.outcome,Outcome::Unknown{why,..} if why.contains(&Reason::NoMergeBase))
    );
}

#[test]
fn full_matrix_inclusions_must_match_each_completed_configuration() {
    let t = BASE.to_owned() + "workflow='.github/workflows/test.yml'\njob='suite'\n" + TWO;
    let ci = "jobs:\n  suite:\n    strategy:\n      matrix:\n        include:\n          - {a: 'on', b: 'on', c: 'on'}\n          - {a: 'off', b: 'off', c: 'off'}\n";
    let r = judged(GENERAL, &[(PATH, &t), (FLOW, ci)], Some(&[]));
    assert_eq!(r.crossings, [Crossing::Beyond], "{:?}", r.outcome);
    unknown(GENERAL, &t, &ci.replace("a: 'off'", "a: 'on'"));
}
