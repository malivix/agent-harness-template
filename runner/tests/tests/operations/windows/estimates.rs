use super::{ALERTS, CANARY, FRESH, Value, item, json, read, setup};

#[test]
fn keep_the_first_crossing_even_if_the_final_evidence_is_smaller() {
    let (root, mut d) = setup(CANARY);
    let r = read(&root, &d, CANARY);
    let peak = item(&r, "peak evidence");
    assert!((peak["value"]["number"].as_f64().unwrap() - 256.0 / 9.0).abs() < 1e-10);
    assert_eq!(peak["worse"], "only counted");
    assert_eq!(r["test_runs"]["tasks"]["first_crossing"], 8);
    let end = item(&r, "final evidence");
    assert!((end["value"]["number"].as_f64().unwrap() - 512.0 / 90.0).abs() < 1e-10);
    assert_eq!(end["worse"], "no");
    d["head"]["observation"]["failures"] = json!([[1, "new"]]);
    for (q, state) in [
        (24999, "only counted"),
        (25000, "only counted"),
        (25001, "no"),
    ] {
        d["head"]["observation"]["share_ppm"] = json!(q);
        d["bases"][0]["observation"]["share_ppm"] = json!(q);
        let at = read(&root, &d, CANARY);
        assert_eq!(item(&at, "peak evidence")["worse"], state, "{q} {at}");
    }
}
#[test]
fn version_probability_does_not_invent_propagation_delay() {
    let (root, mut d) = setup(FRESH);
    let r = read(&root, &d, FRESH);
    let p = item(&r, "within 2 versions");
    assert!((p["value"]["number"].as_f64().unwrap() - 5.0 / 9.0).abs() < 1e-12);
    assert!((p["before"][0]["value"]["number"].as_f64().unwrap() - 8.0 / 9.0).abs() < 1e-12);
    assert_eq!(p["worse"], "only counted");
    assert_eq!(r["found"].as_array().unwrap().len(), 1);
    for o in ["/head/observation", "/bases/0/observation"] {
        let v = d.pointer_mut(o).unwrap();
        v["time"] = json!({"deadline_ms":10,"goal_ppm":800_000,"seed":123,"samples":1000,
             "deliveries_ms":[[0,2,10],[0,9,10]]});
    }
    let timed = read(&root, &d, FRESH);
    let delay = item(&timed, "within 10 ms");
    assert_eq!(delay["value"]["number"], 1.0);
    assert!(delay["text"].as_str().unwrap().contains("simulated"));
    d["head"]["observation"]["time"]["deliveries_ms"] = json!([[0, 40, 60], [0, 25, 100]]);
    let varied = read(&root, &d, FRESH);
    let sample = item(&varied, "within 10 ms");
    let other = read(&root, &d, FRESH);
    assert_eq!(sample, item(&other, "within 10 ms"));
    assert!((0.25..0.42).contains(&sample["value"]["number"].as_f64().unwrap()));
}
#[test]
fn each_incident_gets_one_match_and_a_late_alert_is_not_a_hit() {
    let (root, mut d) = setup(ALERTS);
    let r = read(&root, &d, ALERTS);
    let fraction = item(&r, "slow precision / 1000 ms");
    assert_eq!(fraction["value"]["number"], 1.0 / 3.0);
    assert_eq!(fraction["before"][0]["value"]["number"], 1.0);
    assert_eq!(item(&r, "slow recall / 1000 ms")["value"]["number"], 0.5);
    assert_eq!(
        item(&r, "slow detection ms / 1000 ms")["value"]["number"],
        40.0
    );
    assert_eq!(item(&r, "slow reset ms / 1000 ms")["value"]["number"], 0.0);
    d["head"]["observation"]["alerts"] = json!([]);
    let missed = read(&root, &d, ALERTS);
    assert_eq!(
        item(&missed, "slow recall / 1000 ms")["value"]["number"],
        0.0
    );
    assert_eq!(missed["found"].as_array().unwrap().len(), 1);
}
#[test]
fn very_strong_evidence_keeps_the_first_crossing_and_log_scale() {
    let (root, mut d) = setup(CANARY);
    d["head"]["observation"]["requests"] = json!([2000, 2000]);
    d["head"]["observation"]["failures"] =
        json!((1..=1100).map(|id| json!([id, "new"])).collect::<Vec<_>>());
    let r = read(&root, &d, CANARY);
    assert_eq!(r["test_runs"]["tasks"]["first_crossing"], 8);
    let peak = item(&r, "peak log evidence");
    let expected = 1100.0 * 2.0_f64.ln() - 1101.0_f64.ln();
    assert!((peak["value"]["number"].as_f64().unwrap() - expected).abs() < 1e-8);
    assert_eq!(peak["worse"], "only counted");
}

#[test]
fn a_missing_earlier_trace_does_not_erase_the_version_comparison() {
    let (root, mut d) = setup(FRESH);
    d["head"]["observation"]["time"] = json!({"deadline_ms":10,"goal_ppm":800_000,"seed":123,
        "samples":1000,"deliveries_ms":[[0,2,10]]});
    let r = read(&root, &d, FRESH);
    let p = item(&r, "within 2 versions");
    assert!((p["value"]["number"].as_f64().unwrap() - 5.0 / 9.0).abs() < 1e-12);
    assert!(item(&r, "within 10 ms")["before"][0]["value"].is_null());
}

#[test]
fn reaching_the_exact_version_goal_is_not_a_shortfall() {
    let (root, mut d) = setup(FRESH);
    for (ptr, r) in [("/head/observation", 1), ("/bases/0/observation", 2)] {
        *d.pointer_mut(ptr).unwrap() = json!({"replicas":5,"read":r,"write":1,"versions":1,
             "goal_ppm":200_000,"uniform":true,"repair":false,"time":null});
    }
    let at = read(&root, &d, FRESH);
    assert_eq!(item(&at, "within 1 versions")["worse"], "no");
    for (k, goal) in [(2, 360_000), (3, 488_000)] {
        for (extra, expected) in [(0, "no"), (1, "only counted")] {
            for ptr in ["/head/observation", "/bases/0/observation"] {
                let o = d.pointer_mut(ptr).unwrap();
                o["versions"] = json!(k);
                o["goal_ppm"] = json!(goal + extra);
            }
            let rows = read(&root, &d, FRESH);
            assert_eq!(
                item(&rows, &format!("within {k} versions"))["worse"],
                expected
            );
        }
    }
}

#[test]
fn missing_inputs_cannot_support_an_operational_estimate() {
    for (row, key, value) in [
        (CANARY, "/constant", json!(false)),
        (CANARY, "/requests/0", json!(5)),
        (CANARY, "/failures/1/0", json!(1)),
        (CANARY, "/share_ppm", json!(0)),
        (FRESH, "/repair", json!(true)),
        (FRESH, "/uniform", json!(false)),
        (FRESH, "/read", json!(4)),
        (FRESH, "/replicas", Value::Null),
        (ALERTS, "/tested", json!(false)),
        (ALERTS, "/alerts", json!([[1, 3], [2, 4]])),
        (ALERTS, "/events", json!([[10, 90], [1, 11]])),
    ] {
        let (root, mut d) = setup(row);
        *d["head"]["observation"].pointer_mut(key).unwrap() = value;
        let r = read(&root, &d, row);
        assert_eq!(r["outcome"], "unknown", "{key} {r}");
    }
}
