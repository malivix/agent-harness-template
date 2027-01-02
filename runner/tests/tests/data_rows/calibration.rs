use super::{Scratch, Value, configured_for, json, results};
const FILE: &str = "run.calibration.json";
const ROW: &str = "calibration-error";

fn fixture() -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", FILE, "");
    let snapshot = |revision: &str, bad: bool| {
        json!({
            "revision":revision,"complete":true,"dataset":"items","model":"rank",
            "forecast":"p","outcome":"y","rows":100,"bins":10,"occupied":1,
            "seed":42,"draws":200,"percentile":95,
            "error_nano":if bad {30_000_000_000u64}else{0},
            "brier":if bad {0.33}else{0.09},
            "limit_nano":6_000_000_000u64,
            "simulated_total_nano":480_000_000_000u64
        })
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":snapshot(&head,true),"bases":[snapshot(&base,false)]}),
    )
}
fn row(root: &std::path::Path, d: &Value) -> Value {
    results(
        root,
        FILE,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )[ROW]
        .clone()
}

#[test]
fn keep_probability_error_separate_from_brier_and_expected_noise() {
    let (root, mut data) = fixture();
    let r = row(&root, &data);
    let at = |item: &str| {
        r["found"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["item"] == item)
            .unwrap()
    };
    assert_eq!(r["found"].as_array().map(Vec::len), Some(3), "{r}");
    let error = at("items / rank / ECE");
    assert_eq!(error["value"]["number"], 0.3);
    assert_eq!(error["before"][0]["value"]["number"], 0.0);
    assert_eq!(error["worse"], "only counted");
    assert_eq!(at("items / rank / Brier")["value"]["number"], 0.33);
    assert_eq!(at("items / rank / Brier")["worse"], "no");
    assert_eq!(at("items / rank / expected ECE")["value"]["number"], 0.024);
    assert_eq!(r["test_runs"]["items / rank / ECE"]["occupied"], 1);
    data["head"]["error_nano"] = json!(6_000_000_000u64);
    let tied = row(&root, &data);
    assert!(
        tied["found"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["worse"] == "no"),
        "{tied}"
    );
}

#[test]
fn reject_bad_bins_impossible_scores_and_changed_experiments() {
    let (root, data) = fixture();
    for (ptr, bad) in [
        ("/head/occupied", json!(11)),
        ("/head/bins", json!(0)),
        ("/head/rows", json!(0)),
        ("/head/brier", json!(0.001)),
        ("/head/brier", json!(2)),
        ("/head/percentile", json!(0)),
        ("/head/simulated_total_nano", json!(1)),
        ("/head/limit_nano", json!(101_000_000_000u64)),
        ("/bases/0/forecast", json!("q")),
        ("/bases/0/model", json!("other")),
        ("/bases/0/draws", json!(50)),
        ("/bases/0/seed", json!(9)),
        ("/bases/0/outcome", json!("p")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(row(&root, &copy)["outcome"], "unknown", "{ptr}");
    }
}
