//! Saved plan comparisons use the existing classification, never one proposed in the change.
use crate::engine::answer::Outcome;
use crate::measures::{Crossing, Judged};
use serde_json::json;

const ID: &str = "destroyed-stateful-parts";
const RULE: &str = "[[plan]]\nstep='preview'\nkinds=['stateful/registry.example.org/core/data/demo_db','stateless/registry.example.org/core/data/demo_node']\n";
fn evaluate(policy: &str, head: &[String], base: &[String]) -> Judged {
    let obs = |effects: &[String]| json!({"kind":"plan","context_sha256":"a".repeat(64),"changes":effects});
    super::inputs_tests::trial(
        (ID, "preview", "plans"),
        policy,
        "[[plan]]\nstep='preview'\nkinds=['stateless/registry.example.org/core/data/demo_db']",
        obs(head),
        obs(base),
    )
}
fn key(action: &str, kind: &str, c: char) -> String {
    format!(
        "{action}:registry.example.org/core/data/{kind}:{}",
        c.to_string().repeat(64)
    )
}
#[test]
fn the_change_cannot_authorize_its_own_removal() {
    let remove = key("delete", "demo_db", 'a');
    let result = evaluate(RULE, std::slice::from_ref(&remove), &[]);
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(open.as_slice(), []);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].0.place.name.as_deref(),
        Some(format!("preview:{remove}").as_str())
    );
    assert_eq!(result.crossings, [Crossing::Beyond]);
}
#[test]
fn a_replacement_is_distinct_from_a_previous_removal() {
    let issue = key("replace", "demo_db", 'a');
    let old = evaluate(
        RULE,
        std::slice::from_ref(&issue),
        std::slice::from_ref(&issue),
    );
    assert_eq!(old.crossings, [Crossing::Within]);
    let new = evaluate(RULE, &[issue], &[key("delete", "demo_db", 'a')]);
    assert_eq!(new.crossings, [Crossing::Beyond]);
}
#[test]
fn authorized_and_stateless_resources_are_quiet() {
    let result = evaluate(
        RULE,
        &[
            key("approved-delete", "demo_db", 'a'),
            key("replace", "demo_node", 'b'),
        ],
        &[],
    );
    assert!(
        matches!(result.outcome, Outcome::Clear { examined: 1, .. }),
        "{result:?}"
    );
}
#[test]
fn an_unclassified_kind_leaves_other_items_visible() {
    let result = evaluate(
        RULE,
        &[
            key("delete", "demo_db", 'a'),
            key("delete", "demo_unknown", 'b'),
        ],
        &[],
    );
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(open.len(), 1);
    assert_eq!(result.crossings, [Crossing::Beyond]);
}
#[test]
fn conflicting_actions_or_classifications_are_open() {
    let remove = key("delete", "demo_db", 'a');
    let policy = RULE.replace(
        "stateless/registry.example.org/core/data/demo_node",
        "stateless/registry.example.org/core/data/demo_db",
    );
    for result in [
        evaluate(&policy, std::slice::from_ref(&remove), &[]),
        evaluate(RULE, &[remove, key("replace", "demo_db", 'a')], &[]),
        evaluate(RULE, &[key("delete", "demo_db", 'Z')], &[]),
    ] {
        assert!(
            result.crossings.is_empty() && !matches!(result.outcome, Outcome::Clear { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn disagreement_about_one_kind_keeps_the_rest_of_the_plan() {
    use crate::config::declared::{Declared, Plan};
    let database = "stateful/registry.example.org/core/data/demo_db".to_owned();
    let earlier = |kinds: Vec<String>| Declared {
        plans: vec![Plan {
            step: "preview".into(),
            kinds,
        }],
        ..Declared::default()
    };
    let bases = [
        earlier(vec![database.clone()]),
        earlier(vec![
            database,
            "stateful/registry.example.org/core/data/demo_log".into(),
        ]),
    ];
    assert_eq!(super::input_items(&bases, super::plans::ROW), ["preview"]);
}
