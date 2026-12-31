//! A recorded expression is checked against an existing policy on both sides.
use crate::adapters::{Evidence, EvidenceFact, LeftOut, Request};
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::measures::{Catalog, Crossing, Judged, UNITS};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "licence-conflicts";
const PACKAGE: &str = "cargo/ink@1.2.3";
const LOCK: &str = "lib/Cargo.lock";
const DECLARED: &str = "harness/declared.toml";
const RULE: &str = "licence_allow = ['MIT']\n";

fn sample() -> (Case, Evidence) {
    let lock = r#"version = 4
[[package]]
name = "ink"
version = "1.2.3"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
    let case = Case {
        files: [(LOCK.into(), lock.into()), (DECLARED.into(), RULE.into())].into(),
        base: Some([(DECLARED.into(), RULE.into())].into()),
        ..Case::default()
    };
    let request = Request {
        adapter: "licences".into(),
        id: "example".into(),
        ..Request::default()
    };
    let mut report = Evidence::begin(&request, "cargo-deny", "0.22.3");
    report.done.insert(ROW.into(), vec![PACKAGE.into()]);
    report.facts.push(EvidenceFact {
        row: ROW.into(),
        item: PACKAGE.into(),
        name: Some(PACKAGE.into()),
        value: 1.0,
        unit: Some(crate::sha256::hex(b"MIT")),
        text: Some("GPL-3.0-only".into()),
        path: None,
        line: None,
        base: None,
        tries: None,
    });
    (case, report)
}

fn answer(case: &Case, report: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    let row = catalog.find(ROW).unwrap();
    let unit = UNITS
        .iter()
        .find(|e| e.unit.name() == row.unit)
        .unwrap()
        .unit;
    case.judge(
        row,
        unit,
        Beside {
            evidence: Some(report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn the_conflict_points_to_the_new_locked_version() {
    let (case, report) = sample();
    let judged = answer(&case, &report);
    assert_eq!(judged.crossings, [Crossing::Beyond], "{judged:?}");
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("expected a conflict")
    };
    assert_eq!(open, vec![]);
    assert_eq!(rows[0].1, Newness::New);
    assert_eq!(
        rows[0].0.place.path.as_deref(),
        Some(std::path::Path::new(LOCK))
    );
    assert_eq!(rows[0].0.place.name.as_deref(), Some(PACKAGE));
    assert!(rows[0].0.text.contains("GPL-3.0-only"));
}

#[test]
fn a_preexisting_conflict_is_old_but_a_new_version_is_a_new_choice() {
    let (mut case, report) = sample();
    case.base
        .as_mut()
        .unwrap()
        .insert(LOCK.into(), case.files[LOCK].clone());
    let judged = answer(&case, &report);
    assert_eq!(judged.crossings, [Crossing::Within], "{judged:?}");
    let Outcome::Found { rows, .. } = judged.outcome else {
        panic!("expected a recorded conflict")
    };
    assert_eq!(rows[0].1, Newness::Old);
    case.base
        .as_mut()
        .unwrap()
        .insert(LOCK.into(), case.files[LOCK].replace("1.2.3", "1.2.2"));
    let changed = answer(&case, &report);
    assert_eq!(changed.crossings, [Crossing::Beyond], "{changed:?}");
}

#[test]
fn the_accepted_alternative_needs_the_base_policy() {
    let (mut case, mut report) = sample();
    report.facts[0].value = 0.0;
    report.facts[0].text = Some("MIT OR GPL-3.0-only".into());
    let judged = answer(&case, &report);
    assert!(
        matches!(judged.outcome, Outcome::Clear { examined: 1, .. }),
        "{judged:?}"
    );
    report.facts[0].unit = Some(crate::sha256::hex(b"GPL-3.0-only"));
    case.files
        .insert(DECLARED.into(), "licence_allow=['GPL-3.0-only']".into());
    assert!(matches!(
        answer(&case, &report).outcome,
        Outcome::Unknown { .. }
    ));
    case.base.as_mut().unwrap().clear();
    assert!(matches!(
        answer(&case, &report).outcome,
        Outcome::Unknown { .. }
    ));
}

#[test]
fn an_unrecorded_package_does_not_hide_an_independent_conflict() {
    let (mut case, mut report) = sample();
    let extra = case.files[LOCK]
        .replace("ink", "paper")
        .replace("version = 4\n", "");
    case.files.get_mut(LOCK).unwrap().push_str(&extra);
    report
        .left_out
        .push(LeftOut::new(ROW, "cargo/paper@1.2.3", Reason::NotRecorded));
    let judged = answer(&case, &report);
    assert!(
        matches!(&judged.outcome,Outcome::Found{rows,open,..} if rows.len()==1 && open.len()==1),
        "{judged:?}"
    );
    assert_eq!(judged.crossings, [Crossing::Beyond]);
}

#[test]
fn an_unrelated_lock_keeps_its_own_gap() {
    for (file, text) in [
        ("ui/yarn.lock", "bad"),
        (
            "ui/package-lock.json",
            r#"{"lockfileVersion":3,"packages":{"node_modules/ink":{"version":"1.0.0","resolved":"https://other.invalid/ink.tgz"}}}"#,
        ),
        (
            "go.mod",
            "module example.org/root\nreplace example.org/a => ../a\n",
        ),
    ] {
        let (mut case, report) = sample();
        case.files.insert(file.into(), text.into());
        let judged = answer(&case, &report);
        assert!(
            matches!(&judged.outcome,Outcome::Found{rows,open,..} if rows.len()==1 && !open.is_empty()),
            "{file} {judged:?}"
        );
        assert_eq!(judged.crossings, [Crossing::Beyond]);
    }
}

#[test]
fn two_missing_packages_are_named_separately_even_in_one_lock() {
    let (mut case, mut report) = sample();
    let mut keys = Vec::new();
    let template = case.files[LOCK].replace("version = 4\n", "");
    for name in ["paper", "wood"] {
        case.files
            .get_mut(LOCK)
            .unwrap()
            .push_str(&template.replace("ink", name));
        let key = format!("cargo/{name}@1.2.3");
        report
            .left_out
            .push(LeftOut::new(ROW, &key, Reason::NotRecorded));
        keys.push(key);
    }
    let judged = answer(&case, &report);
    let Outcome::Found { rows, open, .. } = judged.outcome else {
        panic!("expected a conflict")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(open.len(), 2);
    for key in keys {
        assert!(
            open.iter().any(|g| g.path.to_string_lossy().contains(&key)),
            "{open:?}"
        );
    }
}

#[test]
fn an_unpaired_later_base_cannot_prove_that_a_moved_conflict_is_new() {
    use std::{path::Path, sync::Arc};
    let mut base = super::Scope::default();
    base.keys.insert(PACKAGE.into());
    let path = Arc::from(Path::new("earlier/Cargo.lock"));
    base.packages
        .0
        .insert((path, "cargo/ink".into()), [PACKAGE.into()].into());
    let file = Arc::from(Path::new(LOCK));
    let state = base.unpaired(&file, "cargo/ink", PACKAGE);
    assert!(
        matches!(state, crate::engine::answer::BaseMatch::NotKnown(_)),
        "{state:?}"
    );
}

#[test]
fn licence_gaps_distinguish_unknown_origins_without_repeating_the_url() {
    let (mut case, report) = sample();
    case.files.insert(
        "ui/package-lock.json".into(),
        r#"{"lockfileVersion":3,"packages":{
      "node_modules/oak":{"version":"1.0.0","resolved":"https://other.invalid/oak.tgz"},
      "node_modules/elm":{"version":"2.0.0","resolved":"https://other.invalid/elm.tgz"}}}"#
            .into(),
    );
    let judged = answer(&case, &report);
    let Outcome::Found { open, .. } = judged.outcome else {
        panic!("expected a conflict")
    };
    assert_eq!(open.len(), 2, "{open:?}");
    let paths = format!("{open:?}");
    assert!(
        paths.contains("oak@1.0.0")
            && paths.contains("elm@2.0.0")
            && !paths.contains("other.invalid"),
        "{paths}"
    );
}

#[test]
fn the_same_version_cannot_be_both_missing_and_reported() {
    let (case, mut report) = sample();
    report
        .left_out
        .push(LeftOut::new(ROW, PACKAGE, Reason::ItemLeftOut));
    let judged = answer(&case, &report);
    assert!(
        matches!(judged.outcome, Outcome::Unknown { .. }),
        "{judged:?}"
    );
}

#[test]
fn repeated_package_answers_cannot_count_as_success() {
    let (case, mut report) = sample();
    report.facts.push(report.facts[0].clone());
    let judged = answer(&case, &report);
    assert!(
        matches!(judged.outcome, Outcome::Unknown { .. }),
        "{judged:?}"
    );
}
