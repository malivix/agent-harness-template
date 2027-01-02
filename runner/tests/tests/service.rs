use super::{GATES, Scratch, commit, git, profile_of, project, write};
use serde_json::{Value, json};

mod dependencies;
mod erasure;
mod overload;
mod register;
mod replies;
mod spans;
mod totals;

fn fixture() -> (Scratch, String, String) {
    configured("run.load.json", "")
}

fn configured(input: &str, declared: &str) -> (Scratch, String, String) {
    configured_for("service_rig", input, declared)
}

pub(super) fn configured_for(
    adapter: &str,
    input: &str,
    declared: &str,
) -> (Scratch, String, String) {
    let root = project();
    let gates = GATES
        .replace("tool_reports", adapter)
        .replace("lint.sarif", input);
    write(&root, "harness/gates.toml", &gates);
    if !declared.is_empty() {
        write(&root, "harness/declared.toml", declared);
    }
    let base = git(&root, &["rev-parse", "main"]);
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
    (root, head, base)
}

fn load(head: &str, n: u32) -> Value {
    let events: Vec<_> = (0..n).map(|id| json!([id, 0, 80, 100, true])).collect();
    json!({"format":1,"producer":"fixture","version":"1","operation":"stock","complete":true,
       "host":"local","build":"debug","seed":12,"count":n,"period_us":1000,"window_us":1_000_000,
       "dispatch_limit_us":20,"p95_us":100,"minimum_per_s":59,
       "head":{"revision":head,"runs":[{"pair":1,"complete":true,"events":events,
       "flow":{"steady":true,"window_us":1_000_000,"active_us":100*n,"finished":n}}]},"bases":[]})
}

fn profile(root: &std::path::Path, data: &Value) -> Value {
    results(root, "run.load.json", data, &["fast", "--ci", "--rerun"])
}

pub(super) fn results(root: &std::path::Path, input: &str, data: &Value, args: &[&str]) -> Value {
    write(root, &format!("in/{input}"), &data.to_string());
    let (path, log) = profile_of(root, args);
    let report: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut result = json!({});
    for entry in report["rows"].as_array().expect(&log) {
        result[entry["row"].as_str().unwrap()] = entry.clone();
    }
    result
}

const DELAY: &str = "latency-percentile";
const RATE: &str = "throughput";
const FLOW: &str = "littles-law-check";

#[test]
fn the_due_time_includes_the_queue_and_fast_errors_do_not_count() {
    let (root, head, _base) = fixture();
    let mut data = load(&head, 59);
    let rows = profile(&root, &data);
    assert_eq!(
        rows[DELAY]["found"][0]["value"]["number"], 100.0,
        "{}",
        rows[DELAY]
    );
    assert_eq!(rows[DELAY]["found"].as_array().unwrap().len(), 1);
    assert_eq!(
        rows[RATE]["found"][0]["value"]["number"], 59.0,
        "{}",
        rows[RATE]
    );
    assert_eq!(
        rows[FLOW]["found"][0]["value"]["number"], 1.0,
        "{}",
        rows[FLOW]
    );
    data["head"]["runs"][0]["events"][4][4] = json!(false);
    let errors = profile(&root, &data);
    assert_eq!(errors[RATE]["found"][0]["value"]["number"], 58.0);
    assert_eq!(errors[RATE]["found"][0]["worse"], "only counted");
    data["p95_us"] = json!(99);
    let late = profile(&root, &data);
    assert_eq!(late[DELAY]["found"][0]["worse"], "only counted");
    assert_eq!(late[RATE]["outcome"], "unknown");
    data["head"]["runs"][0]["events"][4][1] = json!(21);
    assert_eq!(profile(&root, &data)[DELAY]["outcome"], "unknown");
}

#[test]
fn dispatch_delay_counts_for_users_but_is_outside_the_service() {
    let (root, head, _base) = fixture();
    let mut data = load(&head, 59);
    for event in data["head"]["runs"][0]["events"].as_array_mut().unwrap() {
        event[1] = json!(20);
        event[2] = json!(10);
    }
    data["head"]["runs"][0]["flow"]["active_us"] = json!(59 * 80);
    let rows = profile(&root, &data);
    assert_eq!(rows[FLOW]["found"][0]["value"]["number"], 1.0);
    assert_eq!(rows[DELAY]["found"][0]["value"]["number"], 100.0);
    assert_eq!(rows[RATE]["found"][0]["value"]["number"], 59.0);
}

#[test]
fn a_mismatched_concurrency_meter_leaves_performance_unknown() {
    let (root, head, _base) = fixture();
    let mut data = load(&head, 299);
    assert_eq!(
        profile(&root, &data)[DELAY]["found"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    data["head"]["runs"][0]["flow"]["active_us"] = json!(47840);
    let rows = profile(&root, &data);
    assert_eq!(rows[FLOW]["found"][0]["value"]["number"], 1.6);
    assert_eq!(rows[DELAY]["outcome"], "unknown");
    assert_eq!(rows[RATE]["outcome"], "unknown");
}
