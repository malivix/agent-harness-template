use super::{Scratch, Value, configured_for, json, results};
const FILE: &str = "run.skew.json";
const ROW: &str = "training-serving-skew";

fn fixture() -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", FILE, "");
    let snapshot = |revision: &str, different: u32| {
        json!({
            "revision":revision, "complete":true, "dataset":"items", "key":"id",
            "served":4, "recomputed":4, "paired":4, "count":2, "features":[
             {"name":"weight","unit":"kg","definition":"v1","tolerance_nano":100,"different":different},
             {"name":"cost","unit":"cents","definition":"v2","tolerance_nano":0,"different":0}]
        })
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(&head,1),"bases":[snapshot(&base,0)]}),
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
fn match_features_by_name_and_never_treat_an_absent_key_as_equal() {
    let (root, mut data) = fixture();
    data["bases"][0]["features"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let r = row(&root, &data);
    assert_eq!(r["found"][1]["item"], "items / weight", "{r}");
    assert_eq!(r["found"][1]["value"]["number"], 0.25);
    assert_eq!(r["found"][1]["worse"], "only counted");
    assert_eq!(r["found"][0]["worse"], "no");
    data["head"]["served"] = json!(7);
    data["head"]["recomputed"] = json!(6);
    let partial = row(&root, &data);
    let counts = &partial["test_runs"]["items / weight"];
    assert_eq!(counts["served_only"], 3, "{partial}");
    assert_eq!(counts["recomputed_only"], 2);
    assert_eq!(partial["found"][1]["value"]["number"], 0.25);
    assert_eq!(partial["open"].as_array().map(Vec::len), Some(2));
}

#[test]
fn no_pairs_leave_the_fraction_unknown() {
    let (root, mut data) = fixture();
    data["head"]["paired"] = json!(0);
    data["head"]["features"][0]["different"] = json!(0);
    let r = row(&root, &data);
    // Both features share one missing set of keys. The profile groups equal gaps.
    assert_eq!(r["open"].as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(r["outcome"], "unknown");
    for name in ["items / cost", "items / weight"] {
        assert_eq!(r["test_runs"][name]["paired"], 0);
        assert_eq!(r["test_runs"][name]["served_only"], 4);
        assert_eq!(r["test_runs"][name]["recomputed_only"], 4);
    }
    assert!(r["found"][0].is_null());
}

#[test]
fn incomplete_baseline_cannot_establish_a_new_difference() {
    let (root, mut data) = fixture();
    data["bases"][0]["recomputed"] = json!(5);
    let r = row(&root, &data);
    assert_eq!(r["found"][1]["value"]["number"], 0.25, "{r}");
    // At weak level both an open comparison and a new problem are only counted.
    let before = &r["found"][1]["before"][0];
    assert_eq!(before["why"], "no run on record says it", "{r}");
    assert_eq!(before["value"], Value::Null);
    assert_eq!(r["found"][1]["worse"], "only counted");
    assert_eq!(r["open"].as_array().map(Vec::len), Some(2), "{r}");
    let counts = &r["test_runs"]["items / weight / base 1"];
    assert_eq!(counts["recomputed_only"], 1, "{r}");
    assert_eq!(counts["served_only"], 0);
    assert_eq!(counts["paired"], 4);
    assert_eq!(counts["different"], 0);
}

#[test]
fn compare_only_consistent_complete_pairs_and_definitions() {
    let (root, data) = fixture();
    for (ptr, bad) in [
        ("/head/paired", json!(5)),
        ("/head/served", json!(2)),
        ("/head/count", json!(3)),
        ("/head/features/0/different", json!(5)),
        ("/head/features/0/name", json!("cost")),
        ("/bases/0/key", json!("index")),
        ("/bases/0/features/0/unit", json!("lb")),
        ("/bases/0/features/0/definition", json!("v2")),
        ("/bases/0/features/0/tolerance_nano", json!(0)),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(row(&root, &copy)["outcome"], "unknown", "{ptr}");
    }
}
