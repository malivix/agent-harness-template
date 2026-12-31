//! Build input declarations come from the earlier tree.
use crate::adapters::{Evidence, EvidenceFact, Request};
use crate::engine::answer::Outcome;
use crate::measures::{Catalog, Crossing, Judged};
use crate::parsers::facts::{Beside, Case};
use serde_json::{Value, json};
const ID: &str = "undeclared-build-inputs";
const RULE: &str = "[[build_input]]\nstep='pack'\ninputs=['src/app']\n";
fn reads(inputs: &[&str]) -> Value {
    json!({"kind":"reads","used":inputs})
}
pub(super) fn trial(
    (id, step, unit): (&str, &str, &str),
    policy: &str,
    change: &str,
    head: Value,
    base: Value,
) -> Judged {
    let case = Case {
        files: [("harness/declared.toml".into(), change.into())].into(),
        base: Some([("harness/declared.toml".into(), policy.into())].into()),
        ..Case::default()
    };
    let req = Request {
        adapter: "builds".into(),
        id: "trial".into(),
        bases: vec!["base".into()],
        ..Request::default()
    };
    let mut report = Evidence::begin(&req, "artifacts", "1");
    report.done.insert(id.into(), vec![step.into()]);
    report.facts.push(EvidenceFact {
        row: id.into(),
        item: step.into(),
        name: Some(step.into()),
        unit: Some(unit.into()),
        value: 1.,
        base: None,
        text: Some(Value::Array(vec![head, base]).to_string()),
        path: None,
        line: None,
        tries: None,
    });
    let catalog = Catalog::load().unwrap();
    case.judge(
        catalog.find(id).unwrap(),
        &super::UNIT,
        Beside {
            evidence: Some(&report),
            ..Beside::NOTHING
        },
    )
    .unwrap()
}

fn evaluate(policy: &str, head: Value, base: Value) -> Judged {
    trial(
        (ID, "pack", "inputs"),
        policy,
        "[[build_input]]\nstep='pack'\ninputs=['version.txt']",
        head,
        base,
    )
}

#[test]
fn the_branch_cannot_swap_out_the_expected_inputs() {
    let result = evaluate(RULE, reads(&["version.txt"]), reads(&["src/app"]));
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let mut names: Vec<_> = rows
        .iter()
        .map(|(r, _)| r.place.name.as_deref().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["pack:src/app", "pack:version.txt"]);
    assert_eq!(result.crossings, [Crossing::Beyond, Crossing::Beyond]);
    assert!(rows.iter().any(|(r, _)| r.text.contains("unused")));
    assert!(rows.iter().any(|(r, _)| r.text.contains("undeclared")));
}
#[test]
fn old_issues_are_matched_by_step_and_file() {
    let result = evaluate(
        RULE,
        reads(&["src/app", "version.txt"]),
        reads(&["src/app", "version.txt"]),
    );
    assert_eq!(result.crossings, [Crossing::Within], "{result:?}");
}
#[test]
fn a_complete_match_is_clear() {
    let result = evaluate(RULE, reads(&["src/app"]), reads(&["src/app"]));
    assert!(
        matches!(result.outcome, Outcome::Clear { examined: 1, .. }),
        "{result:?}"
    );
}
#[test]
fn a_controlled_omission_cannot_show_an_unused_file() {
    let head = json!({"kind":"omission","used":["version.txt"],"unchanged":["src/app"]});
    let base = json!({"kind":"omission","used":["src/app"],"unchanged":["version.txt"]});
    let result = evaluate(RULE, head, base);
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0.place.name.as_deref(), Some("pack:version.txt"));
    assert_eq!(open.len(), 1);
    assert!(open[0].path.ends_with("pack:complete reads"));
    assert_eq!(result.crossings, [Crossing::Beyond], "{result:?}");
}
#[test]
fn an_untried_base_file_does_not_make_an_issue_new() {
    let head = json!({"kind":"omission","used":["version.txt"],"unchanged":[]});
    let base = json!({"kind":"omission","used":[],"unchanged":["src/app"]});
    let result = evaluate(RULE, head, base);
    assert_eq!(result.crossings, [Crossing::NotComparable], "{result:?}");
}
#[test]
fn malformed_records_never_report_success() {
    for head in [
        reads(&["../src/app"]),
        reads(&["src/app", "src/app"]),
        json!({"kind":"reads","used":[],"extra":[]}),
        json!({"kind":"omission","used":["x"],"unchanged":["x"]}),
    ] {
        let result = evaluate(RULE, head, reads(&["src/app"]));
        assert!(
            result.crossings.is_empty() && !matches!(result.outcome, Outcome::Clear { .. }),
            "{result:?}"
        );
    }
}
