use super::super::{commit, write};
use super::{Scratch, Value, configured_for, json, results};
const REPORT: &str = "run.split.json";
const ROW: &str = "test-data-leakage";

fn setup(script: &str) -> (Scratch, Value) {
    let (root, _, base) = configured_for("data_rows", REPORT, "");
    write(&root, "src/learn.py", script);
    let head = commit(&root, "feat/a", Some(&base));
    let snapshot = |revision: &str, shared: u32| {
        json!({
            "revision":revision,"dataset":"items","complete":true,"schema":"a".repeat(64),
            "training":10,"testing":5,"shared":shared
        })
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":snapshot(&head,2),"bases":[snapshot(&base,0)]}),
    )
}
fn read(root: &std::path::Path, d: &Value) -> Value {
    results(
        root,
        REPORT,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )[ROW]
        .clone()
}

#[test]
fn shared_records_are_separate_from_fitting_before_a_split() {
    let (root, mut data) = setup("scaler.fit(X)\ntrain, test = train_test_split(X)\n");
    let r = read(&root, &data);
    assert_eq!(r["found"].as_array().map(Vec::len), Some(2), "{r}");
    assert_eq!(r["test_runs"]["items"]["shared"], 2);
    assert!(
        r["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["item"] == "items" && f["new"] == "yes")
    );
    data["head"]["shared"] = json!(0);
    let clean = read(&root, &data);
    assert_eq!(clean["found"].as_array().map(Vec::len), Some(1), "{clean}");
    assert_eq!(clean["test_runs"]["items"]["shared"], 0);
}

#[test]
fn data_alone_can_establish_a_complete_sample_comparison() {
    let (root, head, base) = configured_for("data_rows", REPORT, "");
    let snapshot = |revision: String| {
        json!({
            "revision":revision,"dataset":"items","complete":true,"schema":"a".repeat(64),
            "training":10,"testing":5,"shared":0
        })
    };
    let mut data = json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(head),"bases":[snapshot(base)]});
    let clean = read(&root, &data);
    assert_eq!(clean["outcome"], "clear", "{clean}");
    data["head"]["shared"] = json!(2);
    let shared = read(&root, &data);
    assert_eq!(shared["found"][0]["new"], "yes", "{shared}");
}

#[test]
fn clean_samples_cannot_excuse_an_unreadable_script() {
    let (root, mut data) = setup("x = (\n");
    data["head"]["shared"] = json!(0);
    let r = read(&root, &data);
    assert_eq!(r["test_runs"]["items"]["shared"], 0);
    assert_eq!(r["outcome"], "unknown", "{r}");
}

#[test]
fn a_different_schema_cannot_clear_the_sample_question() {
    let (root, mut data) = setup("train, test = train_test_split(X)\n");
    data["bases"][0]["shared"] = json!(1);
    let old = read(&root, &data);
    assert_eq!(old["found"][0]["new"], "no", "{old}");
    for (ptr, bad) in [
        ("/head/shared", json!(6)),
        ("/head/testing", json!(0)),
        ("/bases/0/schema", json!("b".repeat(64))),
        ("/head/dataset", json!("other")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy)["outcome"], "unknown", "{ptr}");
    }
}
