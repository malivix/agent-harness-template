use super::{Value, configured, json, profile_row};

fn report(head: &str, run: &Value) -> Value {
    json!({"format":1,"producer":"fixture","version":"1","revision":head,"complete":true,"store":"stock","run":run})
}

fn reading<'a>(row: &'a Value, item: &str) -> &'a Value {
    row["found"]
        .as_array()
        .and_then(|obs| obs.iter().find(|f| f["item"] == item))
        .unwrap_or_else(|| panic!("{item} missing in {row}"))
}

const EXTENDED: &[&str] = &["measures", "lint", "lint-report", "--rerun"];

#[test]
fn the_slowest_replica_sets_the_limit_and_the_roster_is_required() {
    let file = "run.replicas.json";
    let (root, head, _base) = configured(file);
    let read = |d: &Value| profile_row(&root, file, "replication-lag", d, EXTENDED);
    let sample = |id: u32| json!({"marker":id,"polls":[["a",[[0,2,true]]],["b",[[25,26,false],[29,30,true]]]]});
    let mut data = report(
        &head,
        &json!({"limit_ms":20,"replicas":["a","b"],"count":1,"samples":[sample(1)]}),
    );
    let row = read(&data);
    assert_eq!(
        reading(&row, "stock maximum ms")["value"]["number"],
        30.0,
        "{row}"
    );
    let late = reading(&row, "stock maximum ms");
    assert_eq!(late["worse"], "only counted", "{row}");
    assert!(late["text"].as_str().unwrap().contains("exceeded"), "{row}");
    assert_eq!(row["found"].as_array().unwrap().len(), 1);
    data["run"]["samples"][0]["polls"][1][1] = json!([[0, 1, false], [15, 26, true]]);
    let gap = read(&data);
    assert_eq!(
        reading(&gap, "stock maximum ms")["worse"],
        "only counted",
        "{gap}"
    );
    assert!(
        reading(&gap, "stock maximum ms")["text"]
            .as_str()
            .unwrap()
            .contains("uncertain"),
        "{gap}"
    );
    data["run"]["samples"][0]["polls"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(read(&data)["outcome"], "unknown");
    data["run"]["replicas"] = json!(["a"]);
    assert_eq!(reading(&read(&data), "stock maximum ms")["worse"], "no");
    assert_eq!(
        reading(&read(&data), "stock maximum ms")["value"]["number"],
        2.0
    );
    data["run"]["replicas"] = json!(["a", "b"]);
    data["run"]["count"] = json!(300);
    data["run"]["samples"] = json!((1..=300).map(sample).collect::<Vec<_>>());
    assert_eq!(
        reading(&read(&data), "stock p99 ms")["value"]["number"],
        30.0
    );
}

#[test]
fn a_restore_needs_the_newest_copy_and_a_matching_manifest() {
    let file = "run.restore.json";
    let (root, head, _base) = configured(file);
    let read = |d: &Value| profile_row(&root, file, "restore-drill", d, EXTENDED);
    let table = json!({"name":"inventory","rows":3,"digest":"a".repeat(64),"newest_ms":92});
    let mut data = report(
        &head,
        &json!({"incident_ms":100,"backups_ms":[95,70],"selected_ms":95,"empty":true,
        "duration_ms":15,"time_limit_ms":12,"age_limit_ms":10,"expected":[table],"restored":[table]}),
    );
    let good = read(&data);
    let late = reading(&good, "stock restore ms");
    assert_eq!(late["worse"], "only counted", "{good}");
    assert!(
        late["text"].as_str().unwrap().contains("exceeded"),
        "{good}"
    );
    assert_eq!(reading(&good, "stock age ms")["value"]["number"], 8.0);
    assert_eq!(reading(&good, "stock age ms")["worse"], "no");
    data["run"]["restored"][0]["digest"] = json!("b".repeat(64));
    let bad = read(&data);
    assert_eq!(
        reading(&bad, "stock mismatched tables")["value"]["number"],
        1.0
    );
    assert_eq!(bad["found"].as_array().unwrap().len(), 1);
    data["run"]["selected_ms"] = json!(70);
    assert_eq!(read(&data)["outcome"], "unknown");
    data["run"]["selected_ms"] = json!(95);
    data["run"]["empty"] = json!(false);
    assert_eq!(read(&data)["outcome"], "unknown");
}
