//! Public examples use only invented releases and budgets.
use crate::engine::answer::{Outcome, Reason};
use crate::measures::shape::tests::judged;
use crate::measures::{Catalog, Crossing, RunWhen, run};

const ROW: &str = "privacy-loss";
const PATH: &str = "harness/declared.toml";
const LEDGER: &str = "[[privacy]]\nversion=1\nname='survey'\nsource='synthetic'\naccounting='additive'\nrelease_count=2\nepsilon_budget='0.3'\ndelta_budget='0.000003'\n";
const FIRST: &str = "[[privacy.release]]\nnumber=1\nid='one'\nepsilon='0.1'\ndelta='0.000001'\n";
const SECOND: &str = "[[privacy.release]]\nnumber=2\nid='two'\nepsilon='0.2'\ndelta='0.000002'\n";
const THIRD: &str = "[[privacy.release]]\nnumber=3\nid='three'\nepsilon='0.001'\ndelta='0'\n";

fn initial() -> String {
    LEDGER.to_owned() + FIRST + SECOND
}
fn totals(text: &str, old: &str, want: &[(&str, f64, Crossing)]) {
    let r = judged(ROW, &[(PATH, text)], Some(&[(PATH, old)]));
    let Outcome::Found { rows, open, .. } = r.outcome else {
        panic!("{:?}", r.outcome)
    };
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(rows.len(), want.len());
    for (name, value, crossing) in want {
        let i = rows
            .iter()
            .position(|(f, _)| f.place.name.as_deref() == Some(*name))
            .unwrap();
        let f = &rows[i].0;
        assert!(
            (f.sides.head.amount.as_number().unwrap() - value).abs() < 1e-14,
            "{f:?}"
        );
        assert_eq!(r.crossings[i], *crossing, "{f:?}");
        assert!(f.text.contains("budget"), "{f:?}");
    }
}
fn uncertain(text: &str, old: &str) {
    let result = judged(ROW, &[(PATH, text)], Some(&[(PATH, old)]));
    assert!(
        matches!(&result.outcome,Outcome::Unknown{why,..}
        if why.iter().any(|r|matches!(r,Reason::UnknownForm|Reason::NothingDeclared|Reason::TooLarge|Reason::PartUnread))),
        "{result:?}"
    );
}

#[test]
fn the_two_components_are_inclusive_and_compared_separately() {
    let t = initial();
    totals(
        &t,
        "",
        &[
            ("survey epsilon", 0.3, Crossing::Within),
            ("survey delta", 0.000_003, Crossing::Within),
        ],
    );
    totals(
        &t.replace("0.000003", "0.000002"),
        "",
        &[
            ("survey epsilon", 0.3, Crossing::Within),
            ("survey delta", 0.000_003, Crossing::Beyond),
        ],
    );
}

#[test]
fn an_append_charges_all_releases_and_cannot_raise_the_budget() {
    let t = initial();
    let extra = t
        .replace("release_count=2", "release_count=3")
        .replace("0.3'", "1.0'")
        + THIRD;
    totals(
        &extra,
        &t,
        &[
            ("survey epsilon", 0.301, Crossing::Beyond),
            ("survey delta", 0.000_003, Crossing::Within),
        ],
    );
}

#[test]
fn a_change_cannot_rewrite_or_remove_old_charges() {
    let t = initial();
    for revised in [
        t.replace("0.2'", "0.0'"),
        t.replace("two", "new"),
        t.replace("release_count=2", "release_count=1")
            .replace(SECOND, ""),
        String::new(),
    ] {
        uncertain(&revised, &t);
    }
}

#[test]
fn a_gap_an_invalid_domain_or_an_unsupported_rule_cannot_pass() {
    let t = initial();
    for invalid in [
        t.replace("number=2", "number=3"),
        t.replace("number=2", "number=1"),
        t.replace("two", "one"),
        t.replace("additive", "other"),
        t.replace("0.1'", "-0.1'"),
        t.replace("0.1'", "NaN'"),
        t.replace("0.000003", "1.0"),
        t.replace("release_count=2", "release_count=3"),
        t.repeat(2),
    ] {
        uncertain(&invalid, "");
    }
}
#[test]
fn a_decimal_beyond_display_precision_still_crosses_the_limit() {
    let t = initial().replace("0.2'", "0.200000000000000001'");
    totals(
        &t,
        "",
        &[
            ("survey epsilon", 0.3, Crossing::Beyond),
            ("survey delta", 0.000_003, Crossing::Within),
        ],
    );
}
#[test]
fn the_ledger_is_opt_in() {
    let cat = Catalog::load().unwrap();
    let row = cat.find(ROW).unwrap();
    assert!(!run::is_due(row, RunWhen::Verify));
    assert!(run::is_due(row, RunWhen::Schedule));
}
#[test]
fn separate_declared_populations_do_not_share_a_total() {
    let t = initial();
    let both = t.clone() + &t.replace("survey", "separate").replace("0.3'", "0.29'");
    totals(
        &both,
        "",
        &[
            ("survey epsilon", 0.3, Crossing::Within),
            ("survey delta", 0.000_003, Crossing::Within),
            ("separate epsilon", 0.3, Crossing::Beyond),
            ("separate delta", 0.000_003, Crossing::Within),
        ],
    );
}
#[test]
fn an_out_of_range_sum_is_never_wrapped_or_clamped() {
    let t = initial().replace("0.2'", "400000000000000000000000000000000000000'");
    uncertain(&t, "");
}
