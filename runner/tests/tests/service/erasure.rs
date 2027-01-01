use super::{Value, configured, json, results};

const FILE: &str = "run.erasure.json";
const ROW: &str = "erasure-completeness";
const ARGS: &[&str] = &["fast", "--ci", "--rerun"];
const STORES: &str = "[[erasure_store]]\nname='primary'\n[[erasure_store]]\nname='index'\n";

fn report(head: &str) -> Value {
    json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":{"revision":head,"created":true,"erased":true,"count":2,
       "stores":[{"name":"primary","before":1,"after":0,"control":true},
       {"name":"index","before":2,"after":1,"control":true}]},"bases":[]})
}

#[test]
fn retention_does_not_replace_a_missing_baseline_read() {
    let (root, _, base) = configured(FILE, &format!("{STORES}retain='invoice'\n"));
    let prior = super::commit(&root, "main", Some(&base));
    super::git(&root, &["update-ref", "refs/remotes/origin/main", &prior]);
    super::write(&root, "src/a.txt", "three\n");
    let head = super::commit(&root, "feat/a", Some(&prior));
    let mut data = report(&head);
    let read = |d: &Value| results(&root, FILE, d, ARGS)[ROW].clone();
    assert_eq!(read(&data)["outcome"], "clear");
    data["head"]["stores"][1]["before"] = Value::Null;
    let row = read(&data);
    assert_eq!(row["outcome"], "unknown", "{row}");
    assert_eq!(row["test_runs"]["index"]["after"], 1);
}

#[test]
fn shallow_history_might_hide_a_required_store() {
    let (root, head, _base) = configured(FILE, STORES);
    super::write(&root, ".git/shallow", &format!("{head}\n"));
    let mut data = report(&head);
    data["head"]["stores"][1]["after"] = json!(0);
    let row = results(
        &root,
        FILE,
        &data,
        &["measures", "lint", "lint-report", "--rerun"],
    )[ROW]
        .clone();
    assert_eq!(row["outcome"], "unknown", "{row}");
}

#[test]
fn deletion_can_create_a_copy_in_an_initially_empty_store() {
    let (root, head, _base) = configured(FILE, STORES);
    let mut data = report(&head);
    data["head"]["stores"][1]["before"] = json!(0);
    let row = results(&root, FILE, &data, ARGS)[ROW].clone();
    assert_eq!(row["found"][0]["item"], "index", "{row}");
    assert_eq!(row["test_runs"]["index"]["after"], 1);
}

#[test]
fn a_new_exception_cannot_cover_a_leftover_copy() {
    let (root, head, _base) = configured(FILE, &format!("{STORES}retain='invoice'\n"));
    let mut data = report(&head);
    let read = |d: &Value| results(&root, FILE, d, ARGS)[ROW].clone();
    let issue = read(&data);
    assert_eq!(issue["found"][0]["item"], "index", "{issue}");
    data["head"]["stores"][1]["after"] = json!(0);
    assert_eq!(read(&data)["outcome"], "clear");
    data["head"]["stores"][1]["before"] = json!(0);
    assert_eq!(read(&data)["outcome"], "unknown");
}

#[test]
fn unread_or_lost_controls_cannot_clear_a_store_or_hide_another_finding() {
    let (root, head, _base) = configured(FILE, STORES);
    let mut data = report(&head);
    let read = |d: &Value| results(&root, FILE, d, ARGS)[ROW].clone();
    data["head"]["stores"][0]["after"] = Value::Null;
    let mixed = read(&data);
    assert_eq!(mixed["found"][0]["item"], "index", "{mixed}");
    assert_eq!(mixed["open"].as_array().map(Vec::len), Some(1), "{mixed}");
    data["head"]["stores"][1]["after"] = json!(0);
    assert_eq!(read(&data)["outcome"], "unknown");
    data["head"]["stores"][0]["after"] = json!(0);
    data["head"]["stores"][0]["control"] = json!(false);
    assert_eq!(read(&data)["outcome"], "unknown");
}

#[test]
fn a_complete_report_needs_both_operations_and_a_unique_inventory() {
    let (root, head, _base) = configured(FILE, STORES);
    for (path, bad) in [
        ("/head/created", json!(false)),
        ("/head/erased", json!(false)),
        ("/head/count", json!(3)),
        ("/head/stores/1/name", json!("primary")),
        ("/head/revision", json!("stale")),
    ] {
        let mut data = report(&head);
        *data.pointer_mut(path).unwrap() = bad;
        let row = results(&root, FILE, &data, ARGS)[ROW].clone();
        assert_eq!(row["outcome"], "unknown", "{path} {row}");
    }
}
