use super::{Value, configured, json, results};

const SPANS: &str = "run.spans.json";
const TAIL: &str = "fan-out-tail";
const LINKS: &str = "undeclared-service-links";
const PARENT: &str = "broken-traces";
const SERVICES: &str =
    "[[service]]\nname='front'\ncalls=[{to='stock'}]\n[[service]]\nname='stock'\n";

fn snapshot(revision: &str, start: u32) -> Value {
    json!({"revision":revision,"complete":true,"full":true,"count":3,"workload":"purchase","seed":32,"slow_us":5,
        "code":[["front","stock"]],"spans":[
        [1,1,"entry",null,"front",null,0,20],
        [1,2,"client",1,"front","stock",1,7],
        [1,3,"client",1,"front","stock",start,start+2]]})
}

fn report(head: &str, base: &str) -> Value {
    json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(head,2),"bases":[snapshot(base,7)]})
}

#[test]
fn parallel_calls_raise_the_tail_and_recall_uses_distinct_links() {
    let (root, head, base) = configured(SPANS, SERVICES);
    let mut data = report(&head, &base);
    data["head"]["spans"][2][5] = json!("tax");
    let run = |d: &Value| results(&root, SPANS, d, &["fast", "--ci", "--rerun"]);
    let rows = run(&data);
    assert_eq!(
        rows[TAIL]["found"][0]["value"]["number"], 0.75,
        "{}",
        rows[TAIL]
    );
    let issue = &rows[LINKS]["found"][0];
    assert_eq!(issue["item"], "front to tax", "{}", rows[LINKS]);
    assert_eq!(issue["new"], "yes");
    assert_eq!(rows[LINKS]["test_runs"]["links"]["matched"], 1);
    assert_eq!(rows[LINKS]["test_runs"]["links"]["observed"], 2);
    data["head"]["spans"][2][3] = json!(99);
    assert_eq!(run(&data)[TAIL]["outcome"], "unknown");
    data["head"]["full"] = json!(false);
    assert_eq!(run(&data)[LINKS]["outcome"], "unknown");
}

#[test]
fn a_detached_call_cannot_hide_a_different_callers_overlap() {
    let (root, head, base) = configured(SPANS, SERVICES);
    let mut data = report(&head, &base);
    data["head"]["spans"]
        .as_array_mut()
        .unwrap()
        .push(json!([2, 1, "client", null, "other", "tax", 0, 2]));
    data["head"]["count"] = json!(4);
    let rows = results(&root, SPANS, &data, &["fast", "--ci", "--rerun"]);
    assert_eq!(
        rows[TAIL]["found"][0]["value"]["number"], 0.75,
        "{}",
        rows[TAIL]
    );
    assert_eq!(rows[TAIL]["open"].as_array().unwrap().len(), 1);
}

#[test]
fn logical_service_names_may_include_hyphens_and_dots() {
    let (root, head, base) = configured(SPANS, SERVICES);
    let mut data = report(&head, &base);
    data["head"]["code"] = json!([["front", "tax-v2.local"]]);
    let rows = results(&root, SPANS, &data, &["fast", "--ci", "--rerun"]);
    assert_eq!(
        rows[LINKS]["found"][0]["item"], "front to tax-v2.local",
        "{}",
        rows[LINKS]
    );
}

#[test]
fn an_unrelated_trace_cannot_explain_a_missing_parent() {
    let (root, head, base) = configured(SPANS, SERVICES);
    let mut data = report(&head, &base);
    data["head"]["spans"][2][0] = json!(2);
    let run = |d: &Value| {
        results(
            &root,
            SPANS,
            d,
            &["measures", "lint", "lint-report", "--rerun"],
        )
    };
    let rows = run(&data);
    let issue = &rows[PARENT]["found"][0];
    assert_eq!(issue["item"], "front to stock", "{}", rows[PARENT]);
    assert_eq!(issue["new"], "yes");
    let ci = results(&root, SPANS, &data, &["fast", "--ci", "--rerun"]);
    assert_eq!(ci[PARENT]["found"][0], *issue);
    assert!(issue["text"].as_str().unwrap().contains("1 of 2"));
    data["bases"][0]["spans"][2][3] = Value::Null;
    assert_eq!(run(&data)[PARENT]["found"][0]["new"], "no");
    data["head"]["full"] = json!(false);
    assert_eq!(run(&data)[PARENT]["outcome"], "unknown");
}
