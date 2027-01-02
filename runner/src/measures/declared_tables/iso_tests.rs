//! Only checks that the project can run count toward the quality model.
use crate::engine::answer::Outcome;
use crate::measures::shape::tests::judged;
use crate::measures::{Catalog, RunWhen, run};

const ROW: &str = "iso-25010-cover";
const D: &str = "harness/declared.toml";
const M: &str = "harness/measures.toml";
const ALLOW: &str =
    "[[allow]]\nrow='iso-25010-cover'\nplace='Safety'\nreason='Offline text conversion'\n";
const OFF: &str = "[flashing]\nlevel='off'\n";

fn missing(head: &str, base: &str, settings: &str) -> Vec<String> {
    let out = judged(
        ROW,
        &[(D, head), (M, "")],
        Some(&[(D, base), (M, settings)]),
    )
    .outcome;
    match out {
        Outcome::Found { rows, open, .. } => {
            assert!(open.is_empty(), "{open:?}");
            rows.into_iter()
                .map(|(f, _)| f.place.name.unwrap().to_string())
                .collect()
        }
        Outcome::Clear { .. } => Vec::new(),
        Outcome::Unchanged { .. }
        | Outcome::NoneNew { .. }
        | Outcome::Unknown { .. }
        | Outcome::NotHere => panic!("{out:?}"),
    }
}

#[test]
fn a_disabled_check_does_not_cover_safety() {
    assert_eq!(missing("", "", ""), Vec::<String>::new());
    assert_eq!(missing("", "", OFF), ["Safety"]);
}
#[test]
fn disabling_all_interaction_checks_leaves_a_second_gap() {
    use std::fmt::Write as _;
    let mut settings = OFF.to_owned();
    for name in [
        "contrast-ratio",
        "target-size",
        "keyboard-tasks",
        "new-accessibility-findings",
        "visual-difference",
        "keystroke-model",
        "lighthouse-score",
    ] {
        writeln!(settings, "[{name}]\nlevel='off'").unwrap();
    }
    let gaps = missing("", "", &settings);
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    assert!(gaps.iter().any(|name| name == "Interaction capability"));
    assert!(gaps.iter().any(|name| name == "Safety"));
}
#[test]
fn only_an_explanation_at_the_base_can_close_a_gap() {
    assert_eq!(missing(ALLOW, "", OFF), ["Safety"]);
    assert_eq!(missing("", ALLOW, OFF), Vec::<String>::new());
    assert_eq!(
        missing("", &ALLOW.replace("Offline text conversion", "  "), OFF),
        ["Safety"]
    );
    assert_eq!(
        missing("", &(ALLOW.to_owned() + "until='2000-01-01'\n"), OFF),
        ["Safety"]
    );
}
#[test]
fn invalid_settings_do_not_give_a_clean_result() {
    let out = judged(ROW, &[(D, "")], Some(&[(M, "[bad")])).outcome;
    assert!(matches!(out, Outcome::Unknown { .. }), "{out:?}");
}
#[test]
fn the_mapping_review_is_optional() {
    let cat = Catalog::load().unwrap();
    let row = cat.find(ROW).unwrap();
    assert!(row.is_built());
    assert!(!run::is_due(row, RunWhen::Verify));
}
