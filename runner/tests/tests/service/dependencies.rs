use super::{Value, configured, json, results};

const FILE: &str = "run.dependencies.json";
const COVER: &str = "dependency-fault-coverage";
const OPTIONAL: &str = "optional-became-critical";
const ALERT: &str = "fault-visibility";
const DECLARED: &str = "
[[service]]
name='shop'
role='critical'
calls=[{to='stock',optional=true}]
[[service]]
name='stock'
[[call_alert]]
caller='shop'
to='stock'
name='availability'
metric='failures'
minimum=1
samples=2
step_ms=1
window_ms=3
objective_ms=4
";

fn report(head: &str, base: &str) -> Value {
    let attempts:Vec<_>=["timeout","refused","server","body"].into_iter().map(|fault|json!({
        "from":"shop","to":"stock","fault":fault,"injected":true,"hits":1,"assertion":"passed",
        "monitor":{"elapsed_ms":8,"retried":false,"valid":false,"complete":true,
        "metric":"failures","points":[[0,0],[1,1],[2,1],[3,0]],"alerts":[["availability",2]]}
    })).collect();
    let snapshot = |revision: &str, rows: Vec<Value>, blocked: Vec<Value>| {
        json!({
        "revision":revision,"ready":true,"complete":true,"seed":3,"count":rows.len()+blocked.len(),
        "attempts":rows,"blocked":blocked})
    };
    let blocked = json!({"entry":"shop","from":"shop","to":"stock","healthy":true,
        "disabled":true,"hits":1,"valid":true});
    json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(head,attempts,vec![blocked]),"bases":[snapshot(base,vec![],vec![])]})
}

fn run(root: &std::path::Path, data: &Value) -> Value {
    results(root, FILE, data, &["fast", "--ci", "--rerun"])
}

#[test]
fn the_test_has_to_reach_the_double_and_check_the_outcome() {
    let (root, head, base) = configured(FILE, DECLARED);
    let mut data = report(&head, &base);
    data["head"]["attempts"][0]["hits"] = json!(0);
    data["head"]["attempts"][1]["assertion"] = json!("missing");
    let rows = run(&root, &data);
    assert_eq!(
        rows[COVER]["found"].as_array().map(Vec::len),
        Some(2),
        "{}",
        rows[COVER]
    );
    assert_eq!(rows[COVER]["test_runs"]["shop to stock"]["covered"], 2);
    assert_eq!(rows[COVER]["test_runs"]["shop to stock"]["total"], 4);
    assert_eq!(rows[COVER]["found"][0]["new"], "yes");
    data["head"]["attempts"][0]["hits"] = json!(1);
    data["head"]["attempts"][1]["assertion"] = json!("passed");
    assert_eq!(run(&root, &data)[COVER]["outcome"], "clear");
}

#[test]
fn an_optional_helper_can_return_a_valid_degraded_result() {
    let (root, head, base) = configured(FILE, DECLARED);
    let mut data = report(&head, &base);
    assert_eq!(run(&root, &data)[OPTIONAL]["outcome"], "clear");
    data["head"]["blocked"][0]["valid"] = json!(false);
    let rows = run(&root, &data);
    assert_eq!(
        rows[OPTIONAL]["found"][0]["new"], "yes",
        "{}",
        rows[OPTIONAL]
    );
    data["head"]["blocked"][0]["healthy"] = json!(false);
    assert_eq!(run(&root, &data)[OPTIONAL]["outcome"], "unknown");
}

#[test]
fn only_the_expected_alert_after_the_trigger_counts() {
    let (root, head, base) = configured(FILE, DECLARED);
    let mut data = report(&head, &base);
    data["head"]["attempts"][0]["monitor"]["alerts"] =
        json!([["unrelated", 2], ["availability", 4]]);
    let rows = run(&root, &data);
    assert_eq!(
        rows[ALERT]["found"][0]["item"], "shop to stock timeout",
        "{}",
        rows[ALERT]
    );
    data["head"]["attempts"][0]["monitor"]["alerts"] = json!([["availability", 3]]);
    assert_eq!(run(&root, &data)[ALERT]["outcome"], "clear");
    data["head"]["attempts"][0]["monitor"]["points"] = json!([[0, 0], [1, 1]]);
    assert_eq!(run(&root, &data)[ALERT]["outcome"], "unknown");
}

#[test]
fn retry_credit_needs_the_expected_series_through_the_deadline() {
    let (root, head, base) = configured(FILE, DECLARED);
    let mut data = report(&head, &base);
    let monitor = &mut data["head"]["attempts"][0]["monitor"];
    monitor["retried"] = json!(true);
    monitor["valid"] = json!(true);
    monitor["elapsed_ms"] = json!(3);
    monitor["points"] = json!([]);
    assert_eq!(run(&root, &data)[ALERT]["outcome"], "unknown");
}

#[test]
fn one_good_alert_does_not_clear_a_misspelled_rule() {
    let extra = DECLARED
        .split_once("[[call_alert]]")
        .unwrap()
        .1
        .replace("stock", "stcok");
    let (root, head, base) = configured(FILE, &format!("{DECLARED}\n[[call_alert]]{extra}"));
    let data = report(&head, &base);
    assert_eq!(run(&root, &data)[ALERT]["outcome"], "unknown");
}
