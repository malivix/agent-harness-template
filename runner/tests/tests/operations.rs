use super::Scratch;
use super::service::{configured_for, results};
use serde_json::{Value, json};
mod windows;

const LAG: &str = "consumer-lag-slope";
const REPORT: &str = "run.lag.json";

fn setup() -> (Scratch, Value) {
    let (root, head, base) = configured_for("operations", REPORT, "");
    let sample = |revision: String, values: [u32; 4]| {
        json!({
            "revision":revision,"queue":"tasks","complete":true,"unit":"ms",
            "window":3,"reset":false,"count":4,
            "samples":[[0,values[0]],[1,values[1]],[2,values[2]],[3,values[3]]]
        })
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":sample(head,[0,0,1,1]),"bases":[sample(base,[2,2,2,2])]}),
    )
}
fn lag(root: &std::path::Path, d: &Value) -> Value {
    results(
        root,
        REPORT,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )[LAG]
        .clone()
}

#[test]
fn report_end_lag_separately_from_the_median_pairwise_slope() {
    let (root, mut data) = setup();
    let r = lag(&root, &data);
    assert_eq!(r["found"].as_array().map(Vec::len), Some(2), "{r}");
    let find = |name: &str| {
        r["found"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["item"] == name)
            .unwrap()
    };
    let slope = find("tasks / slope");
    assert_eq!(slope["value"]["number"], 5.0 / 12.0);
    assert_eq!(slope["before"][0]["value"]["number"], 0.0);
    assert_eq!(slope["worse"], "only counted");
    assert!(slope["text"].as_str().unwrap().contains("3 ms"));
    assert_eq!(find("tasks / end lag")["value"]["number"], 1.0);
    data["head"]["samples"] = json!([[0, 3], [1, 9], [2, 9], [3, 3]]);
    let drained = lag(&root, &data);
    assert!(
        drained["found"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["worse"] == "no"),
        "{drained}"
    );
    let fast = results(&root, REPORT, &data, &["fast", "--ci", "--rerun"]);
    assert!(fast.get(LAG).is_none());
}

#[test]
fn lag_may_grow_faster_than_elapsed_time() {
    let (root, mut data) = setup();
    data["head"]["samples"] = json!([[0, 0], [1, 3], [2, 6], [3, 9]]);
    let r = lag(&root, &data);
    assert!(
        r["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["item"] == "tasks / slope" && f["value"]["number"] == 3.0),
        "{r}"
    );
}

#[test]
fn require_matching_queues_windows_and_continuous_series() {
    let (root, data) = setup();
    for (ptr, bad) in [
        ("/head/reset", json!(true)),
        ("/head/unit", json!("s")),
        ("/head/complete", json!(false)),
        ("/head/count", json!(3)),
        ("/head/samples/1/0", json!(2)),
        ("/head/samples/0/0", json!(1)),
        ("/head/samples/3/0", json!(4)),
        ("/head/samples/1/1", Value::Null),
        ("/bases/0/queue", json!("other")),
        ("/bases/0/window", json!(4)),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(lag(&root, &copy)["outcome"], "unknown", "{ptr}");
    }
}
