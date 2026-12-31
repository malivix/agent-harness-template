//! A second setup run is compared by effect, against the same starting image.
use crate::engine::answer::Outcome;
use crate::measures::{Crossing, Judged};
use serde_json::{Value, json};
const ID: &str = "setup-idempotence";
const RULE: &str = "[[setup]]\nstep='install'\nallow_restarts=['worker']\n";

fn setup(changes: &[&str]) -> Value {
    json!({"kind":"setup","changes":changes,"counts":[2,2],"image_sha256":"a".repeat(64)})
}
fn evaluate(policy: &str, head: Value, base: Value) -> Judged {
    super::inputs_tests::trial(
        (ID, "install", "setup"),
        policy,
        "[[setup]]\nstep='install'\nallow_restarts=['server','worker']",
        head,
        base,
    )
}

#[test]
fn only_previously_authorized_restarts_are_quiet() {
    let result = evaluate(
        RULE,
        setup(&["changed:worker", "restart:server", "restart:worker"]),
        setup(&[]),
    );
    let Outcome::Found { rows, open, .. } = &result.outcome else {
        panic!("{result:?}")
    };
    assert!(open.is_empty(), "{open:?}");
    let mut names: Vec<_> = rows
        .iter()
        .map(|(r, _)| r.place.name.as_deref().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["install:changed:worker", "install:restart:server"]);
    assert_eq!(result.crossings, [Crossing::Beyond, Crossing::Beyond]);
    assert!(rows.iter().all(|(r, _)| r.text.contains("2 changes")));
}
#[test]
fn earlier_changes_match_on_action_too() {
    let result = evaluate(RULE, setup(&["changed:old"]), setup(&["changed:old"]));
    assert_eq!(result.crossings, [Crossing::Within], "{result:?}");
    let mut head = setup(&["removed:old"]);
    head["counts"] = json!([2, 1]);
    let changed = evaluate(RULE, head, setup(&["changed:old"]));
    assert_eq!(changed.crossings, [Crossing::Beyond], "{changed:?}");
}
#[test]
fn an_allowed_restart_and_stable_files_are_clear() {
    let result = evaluate(RULE, setup(&["restart:worker"]), setup(&[]));
    assert!(
        matches!(result.outcome, Outcome::Clear { examined: 1, .. }),
        "{result:?}"
    );
}
#[test]
fn incomplete_or_impossible_reports_do_not_count() {
    for (field, val) in [
        ("changes", json!(["added:app"])),
        ("changes", json!(["changed:app", "changed:app"])),
        ("changes", json!(["changed:app", "removed:app"])),
        ("changes", json!(["changed:../file"])),
        ("counts", json!([1])),
        ("image_sha256", json!("b".repeat(64))),
        ("kind", json!("reads")),
    ] {
        let mut head = setup(&[]);
        head[field] = val;
        let result = evaluate(RULE, head, setup(&[]));
        assert!(
            result.crossings.is_empty() && !matches!(result.outcome, Outcome::Clear { .. }),
            "{result:?}"
        );
    }
}

#[test]
fn the_same_file_can_only_become_a_directory_between_passes() {
    let mut head = setup(&["added:cfg", "added:cfg/sub/app"]);
    head["counts"] = json!([0, 2]);
    let invalid = evaluate(RULE, head, setup(&[]));
    assert!(invalid.crossings.is_empty(), "{invalid:?}");
    let transition = setup(&["added:cfg/app", "removed:cfg"]);
    let valid = evaluate(RULE, transition, setup(&[]));
    assert_eq!(valid.crossings, [Crossing::Beyond, Crossing::Beyond]);
}
