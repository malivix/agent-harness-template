use super::{Value, configured, json, results};

const FILE: &str = "run.overload.json";
const WORK: &str = "goodput-under-overload";
const USE: &str = "resource-saturation";
const RUN: &[&str] = &["measures", "lint", "lint-report", "--rerun"];

fn sample(revision: &str) -> Value {
    let events: Vec<_> = (0..10).map(|id| json!([id, 0, 0, 5, true])).collect();
    json!({"revision":revision,"complete":true,"ready":true,"restarts":0,
       "load":{"operation":"stock","host":"local","build":"release","seed":1,
       "count":2,"period_us":10,"deadline_us":5,"dispatch_limit_us":1,"resources":["pool"]},
       "events":events,"meters":[{"name":"pool","slots":1,"samples":[[14,0,0],[10,0,0],[10,0,0],[10,0,0]]}]})
}

fn report(head: &str, base: &str) -> Value {
    json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":sample(head),"bases":[sample(base)]})
}

fn finding<'a>(row: &'a Value, item: &str) -> &'a Value {
    row["found"]
        .as_array()
        .expect("expected measurements")
        .iter()
        .find(|f| f["item"] == item)
        .unwrap_or_else(|| panic!("{row}"))
}

#[test]
fn overdue_and_invalid_calls_lose_credit_and_only_sustained_recovery_counts() {
    let (root, head, base) = configured(FILE, "");
    let mut data = report(&head, &base);
    let read = |d: &Value| results(&root, FILE, d, RUN);
    data["head"]["events"][2][3] = json!(6);
    data["head"]["events"][5][4] = json!(false);
    data["head"]["events"][6][4] = json!(false);
    data["head"]["events"].as_array_mut().unwrap().reverse();
    let rows = read(&data);
    assert_eq!(finding(&rows[WORK], "stock timely")["value"]["number"], 2.0);
    assert_eq!(
        finding(&rows[WORK], "stock recovered us")["value"]["number"],
        20.0
    );
    assert_eq!(
        finding(&rows[WORK], "stock timely")["worse"],
        "only counted"
    );
    data["head"]["restarts"] = json!(1);
    data["bases"][0]["restarts"] = json!(1);
    let failed = read(&data);
    let recovery = finding(&failed[WORK], "stock recovered us");
    assert_eq!(recovery["value"]["number"], 0.0);
    // Both failed. It violates the absolute requirement but did not get worse.
    assert_eq!(recovery["worse"], "no", "{recovery}");
    assert_eq!(failed[WORK]["test_runs"]["recovery"]["recovered"], 0);
    data["bases"][0]["restarts"] = json!(0);
    let new_failure = read(&data);
    assert_eq!(
        finding(&new_failure[WORK], "stock recovered us")["worse"],
        "only counted"
    );
}

#[test]
fn equal_busy_time_can_hide_a_wait_and_missing_meters_do_not_erase_replies() {
    let (root, head, base) = configured(FILE, "");
    let mut data = report(&head, &base);
    let read = |d: &Value| results(&root, FILE, d, RUN);
    let key = "stock pool";
    assert_eq!(finding(&read(&data)[USE], key)["worse"], "no");
    data["head"]["meters"][0]["samples"][1] = json!([10, 4, 2]);
    let busy = read(&data);
    assert_eq!(finding(&busy[USE], key)["value"]["number"], 70.0);
    assert!(
        finding(&busy[USE], key)["text"]
            .as_str()
            .unwrap()
            .contains("Slots 1, previously [1].")
    );
    assert_eq!(finding(&busy[USE], key)["worse"], "only counted");
    data["head"]["meters"] = json!([]);
    let missing = read(&data);
    assert_eq!(missing[USE]["outcome"], "unknown");
    assert_eq!(
        finding(&missing[WORK], "stock timely")["value"]["number"],
        4.0
    );
}

#[test]
fn normalize_by_current_capacity_and_apply_a_declared_target() {
    let (root, head, base) = configured(
        FILE,
        "[[limit]]\nrow='resource-saturation'\nplace='stock pool'\nunit='percent'\nvalue=90\n",
    );
    let mut data = report(&head, &base);
    let read = |d: &Value| results(&root, FILE, d, RUN);
    data["head"]["meters"][0]["slots"] = json!(2);
    data["head"]["meters"][0]["samples"][1] = json!([36, 0, 0]);
    let at = read(&data);
    let pool = finding(&at[USE], "stock pool");
    assert_eq!(pool["value"]["number"], 90.0);
    assert_eq!(pool["worse"], "no", "{pool}");
    data["head"]["meters"][0]["samples"][1] = json!([37, 0, 0]);
    assert_eq!(
        finding(&read(&data)[USE], "stock pool")["worse"],
        "only counted"
    );
}

#[test]
fn no_credit_for_missing_duplicate_or_mismatched_comparisons() {
    let (root, head, base) = configured(FILE, "");
    for (path, bad) in [
        ("/head/events/0/0", json!(1)),
        ("/bases/0/events", json!([])),
        ("/head/events/3/1", json!(2)),
        ("/head/complete", json!(false)),
        ("/bases/0/load/seed", json!(4)),
        ("/bases", json!([])),
    ] {
        let mut data = report(&head, &base);
        *data.pointer_mut(path).unwrap() = bad;
        let rows = results(&root, FILE, &data, RUN);
        assert_eq!(rows[WORK]["outcome"], "unknown", "{path} {}", rows[WORK]);
        assert_eq!(rows[USE]["outcome"], "unknown", "{path} {}", rows[USE]);
    }
}

#[test]
fn losing_the_normal_baseline_leaves_the_queue_measurement_available() {
    let (root, head, base) = configured(FILE, "");
    let mut data = report(&head, &base);
    for i in [0, 1] {
        data["head"]["events"][i][4] = json!(false);
    }
    let rows = results(&root, FILE, &data, RUN);
    assert_eq!(rows[WORK]["outcome"], "unknown");
    assert_eq!(finding(&rows[USE], "stock pool")["value"]["number"], 70.0);
}
