use super::{GATES, Scratch, Value, commit, git, json, project, results, write};

const FILE: &str = "run.replies.json";
const SPEC: &str = "api/openapi.json";
const CONTRACT: &str = "answers-off-contract";
const STATUS: &str = "wrong-success-answers";
const COVER: &str = "operation-coverage";

fn fixture() -> (Scratch, Value) {
    let root = project();
    let gates = GATES
        .replace("tool_reports", "service_rig")
        .replace("lint.sarif", FILE);
    write(&root, "harness/gates.toml", &gates);
    let mut doc = json!({"openapi":"3.0.3","paths":{"/items/{id}":{"get":{"responses":{
        "200":{"headers":{"X-Page":{"required":true,"schema":{"type":"integer"}}},
        "content":{"application/json":{"schema":{"type":"object","required":["id"],
        "properties":{"id":{"type":"integer"}}}}}},"204":{"description":"empty"}}}}}});
    let before = doc.to_string();
    write(&root, SPEC, &before);
    let base = commit(&root, "main", None);
    doc["paths"]["/items/{id}"]["put"] = json!({"responses":{"204":{"description":"empty"}}});
    let now = doc.to_string();
    write(&root, SPEC, &now);
    let head = commit(&root, "feat/a", Some(&base));
    git(&root, &["update-ref", "refs/remotes/origin/main", &base]);
    git(
        &root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    let snapshot = |revision: String, document: String| {
        json!({
        "revision":revision,"document":document,"spec":SPEC,"prefix":"/api","complete":true,
        "ready":true,"seed":3,"count":1,"requests":[{"case":"sample","method":"GET","generated":false,
        "path":"/api/items/35?view=short","valid":true,"status":200,
        "headers":[["x-page","1"]],"body":[{"id":35}]}]})
    };
    let report = json!({"format":1,"producer":"example","version":"1","complete":true,
                       "head":snapshot(head,now),"bases":[snapshot(base,before)]});
    (root, report)
}

fn run(root: &std::path::Path, report: &Value) -> Value {
    results(root, FILE, report, &["fast", "--ci", "--rerun"])
}

#[test]
fn the_contract_keeps_header_failures_separate_from_body_failures() {
    let (root, mut data) = fixture();
    data["head"]["requests"][0]["body"] = json!([{"id":"private_fixture_value"}]);
    data["head"]["requests"][0]["headers"] = json!([]);
    let rows = run(&root, &data);
    let found = &rows[CONTRACT]["found"];
    assert_eq!(
        found.as_array().map(Vec::len),
        Some(2),
        "{}",
        rows[CONTRACT]
    );
    assert!(found.as_array().unwrap().iter().all(|f| f["new"] == "yes"));
    assert!(!rows.to_string().contains("private_fixture_value"));
    data["bases"][0]["requests"][0]["body"] = json!([{"id":"old"}]);
    let again = run(&root, &data);
    let reports = again[CONTRACT]["found"].as_array().unwrap();
    assert_eq!(reports.iter().filter(|f| f["new"] == "yes").count(), 1);
    assert_eq!(reports.iter().filter(|f| f["new"] == "no").count(), 1);
}

#[test]
fn repeated_gets_do_not_cover_a_new_put_and_a_missing_run_is_unknown() {
    let (root, mut data) = fixture();
    let mut another = data["head"]["requests"][0].clone();
    another["case"] = json!("second");
    data["head"]["requests"]
        .as_array_mut()
        .unwrap()
        .push(another);
    data["head"]["count"] = json!(2);
    let rows = run(&root, &data);
    assert_eq!(
        rows[COVER]["found"][0]["item"], "PUT /items/{id}",
        "{}",
        rows[COVER]
    );
    let last = &mut data["head"]["requests"][1];
    last["method"] = json!("PUT");
    last["status"] = json!(204);
    last["body"] = json!([]);
    let covered = run(&root, &data);
    assert_eq!(covered[COVER]["outcome"], "clear", "{}", covered[COVER]);
    data["head"]["ready"] = json!(false);
    for row in [COVER, CONTRACT, STATUS] {
        assert_eq!(run(&root, &data)[row]["outcome"], "unknown");
    }
}

#[test]
fn an_error_envelope_is_not_an_empty_error_list() {
    let (root, mut data) = fixture();
    data["head"]["requests"][0]["body"] = json!([{"error":"unavailable"}]);
    let rows = run(&root, &data);
    assert_eq!(rows[STATUS]["found"][0]["new"], "yes", "{}", rows[STATUS]);
    data["head"]["requests"][0]["body"] = json!([{"id":7,"errors":[]}]);
    let clean = run(&root, &data);
    assert_eq!(clean[STATUS]["outcome"], "clear", "{}", clean[STATUS]);
    data["head"]["document"] = data["bases"][0]["document"].clone();
    assert_eq!(run(&root, &data)[COVER]["outcome"], "unknown");
}

#[test]
fn no_test_credit_without_a_recorded_source() {
    let (root, mut data) = fixture();
    data["head"]["count"] = json!(2);
    data["head"]["requests"]
        .as_array_mut()
        .unwrap()
        .push(json!({"case":"save","method":"PUT","path":"/api/items/35",
        "valid":true,"status":204,"headers":[],"body":[]}));
    assert_eq!(run(&root, &data)[COVER]["outcome"], "unknown");
    data["head"]["requests"][1]["generated"] = json!(true);
    let issue = run(&root, &data);
    assert_eq!(issue[COVER]["found"][0]["new"], "yes", "{}", issue[COVER]);
}

#[test]
fn one_unmatched_path_leaves_the_other_finding_intact() {
    let (root, mut data) = fixture();
    data["head"]["requests"][0]["body"] = json!([{"id":"wrong"}]);
    data["head"]["count"] = json!(2);
    data["head"]["requests"]
        .as_array_mut()
        .unwrap()
        .push(json!({"case":"other","method":"GET","path":"/api/extra",
        "valid":true,"generated":false,"status":204,"headers":[],"body":[]}));
    let rows = run(&root, &data);
    assert_eq!(
        rows[CONTRACT]["found"][0]["new"], "yes",
        "{}",
        rows[CONTRACT]
    );
    assert_eq!(rows[CONTRACT]["open"].as_array().map(Vec::len), Some(1));
}
