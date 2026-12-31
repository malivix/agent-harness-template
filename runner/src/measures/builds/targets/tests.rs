//! The declared builds include the empty feature set and each available feature.
use crate::adapters::{Evidence, EvidenceFact, LeftOut, Request};
use crate::engine::answer::{Outcome, Reason};
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};

const ROW: &str = "builds-per-target";
const POLICY: &str = "[[build_target]]\nmanifest='Cargo.toml'\ntarget='aarch64-apple-darwin'\noptions=['trace','fast']\n";

fn sample() -> (Case, Evidence) {
    let files = [
        ("harness/declared.toml".to_owned(), POLICY.to_owned()),
        (
            "Cargo.toml".to_owned(),
            "[package]\nname='app'\nversion='1.0.0'\n[features]\ntrace=[]\nfast=[]\n".to_owned(),
        ),
    ];
    let case = Case {
        files: files.clone().into(),
        base: Some(files.into()),
        ..Case::default()
    };
    let request = Request {
        adapter: "builds".into(),
        id: "trial".into(),
        bases: vec!["base".into()],
        ..Request::default()
    };
    let mut report = Evidence::begin(&request, "artifacts", "1");
    for features in ["", "fast", "trace", "fast,trace"] {
        let item = format!("Cargo.toml@aarch64-apple-darwin[{features}]");
        report
            .done
            .entry(ROW.into())
            .or_default()
            .push(item.clone());
        report.facts.push(EvidenceFact {
            row: ROW.into(),
            item: item.clone(),
            name: Some(item),
            unit: Some("failed".into()),
            value: if features == "fast" { 1. } else { 0. },
            base: Some(0.),
            text: None,
            path: None,
            line: None,
            tries: None,
        });
    }
    (case, report)
}

fn evaluate(case: &Case, report: &Evidence) -> Judged {
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(ROW).unwrap(),
        &super::super::UNIT,
        Beside {
            evidence: Some(report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

#[test]
fn the_branch_cannot_erase_a_broken_single_feature() {
    let (mut case, report) = sample();
    case.files.remove("harness/declared.toml");
    let judged = evaluate(&case, &report);
    let Outcome::Found { rows, open, .. } = &judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert!(open.is_empty(), "{open:?}");
    assert_eq!(
        rows[0].0.place.name.as_deref(),
        Some(report.facts[1].item.as_str())
    );
    assert_eq!(judged.crossings, [Crossing::Beyond]);
    assert!(rows[0].0.text.contains("3 of 4"), "{rows:?}");
}

#[test]
fn a_preexisting_error_is_not_a_new_failure() {
    let (case, mut report) = sample();
    report.facts[1].base = Some(1.);
    let judged = evaluate(&case, &report);
    assert_eq!(judged.crossings, [Crossing::Within], "{judged:?}");
}

#[test]
fn a_missing_compiler_does_not_hide_another_failure() {
    let (case, mut report) = sample();
    let key = report.done.get_mut(ROW).unwrap().pop().unwrap();
    report.facts.pop();
    report
        .left_out
        .push(LeftOut::new(ROW, &key, Reason::ToolAbsent));
    let judged = evaluate(&case, &report);
    let Outcome::Found { rows, open, .. } = &judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(open.len(), 1);
    assert_eq!(judged.crossings, [Crossing::Beyond], "{judged:?}");
    assert_eq!(open[0].reason, Reason::ToolAbsent);
    assert!(open[0].path.ends_with(key));
}

#[test]
fn a_passing_build_has_no_finding() {
    let (case, mut report) = sample();
    report.facts[1].value = 0.;
    let judged = evaluate(&case, &report);
    assert!(
        matches!(judged.outcome, Outcome::Clear { examined: 4, .. }),
        "{judged:?}"
    );
}

#[test]
fn an_unrelated_invalid_option_does_not_hide_a_rust_failure() {
    let (mut case, report) = sample();
    case.base.as_mut().unwrap().get_mut("harness/declared.toml").unwrap().push_str(
        "\n[[build_target]]\nmanifest='lib/go.mod'\ntarget='linux-arm64'\noptions=['bad','bad']\n");
    let judged = evaluate(&case, &report);
    let Outcome::Found { open, .. } = &judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(open.len(), 1);
    assert_eq!(judged.crossings, [Crossing::Beyond]);
}

#[test]
fn a_missing_base_leaves_the_head_visible_but_its_newness_open() {
    let (case, mut report) = sample();
    report.facts[1].base = Some(2.);
    let judged = evaluate(&case, &report);
    let Outcome::Found { rows, .. } = &judged.outcome else {
        panic!("{judged:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(judged.crossings, [Crossing::NotComparable]);
}

#[test]
fn the_exporter_and_runner_both_reject_flag_like_paths() {
    let target = crate::config::declared::BuildTarget {
        manifest: "-dir/Cargo.toml".into(),
        target: "aarch64-apple-darwin".into(),
        options: vec![],
    };
    assert!(target.key().is_none());
}

#[test]
fn the_combined_bound_includes_invalid_declarations() {
    use crate::config::declared::{BuildTarget, Declared};
    let target = |name: String, options: Vec<String>| BuildTarget {
        manifest: "lib/go.mod".into(),
        target: name,
        options,
    };
    let mut a = Declared::default();
    a.build_targets
        .extend((0..4095).map(|i| target(format!("p{i}"), vec!["fast".into()])));
    a.build_targets
        .push(target("z".into(), vec!["bad".into(), "bad".into()]));
    let mut b = a.clone();
    a.build_targets.push(target("x".into(), Vec::new()));
    b.build_targets.push(target("y".into(), Vec::new()));
    assert_eq!(super::matrix(&[a, b]).err(), Some(Reason::TooLarge));
}
