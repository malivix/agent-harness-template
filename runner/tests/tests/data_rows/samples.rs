use super::{Scratch, Value, configured_for, json, results};

const FILE: &str = "run.samples.json";
const DISTANCE: &str = "distribution-distance";
const STABILITY: &str = "population-stability-index";

fn fixture() -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", FILE, "");
    let snapshot = |revision: &str, current: [u32; 2], gap: f64| {
        json!({
            "revision":revision,"complete":true,"dataset":"items","reference":"winter",
            "n":100,"m":100,"count":1,"features":[
             {"name":"weight","unit":"kg","signature":"b".repeat(64),"ks":gap,"w1":gap*4.0,
              "bins":{"scheme":"a".repeat(64),"seed":42,"draws":200,"percentile":95,
                  "reference":[50,50],"current":current,"boundary":[35,65]}}
            ]
        })
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":snapshot(&head,[0,100],0.5),"bases":[snapshot(&base,[50,50],0.0)]}),
    )
}

fn read(root: &std::path::Path, d: &Value) -> Value {
    results(
        root,
        FILE,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )
}

#[test]
fn the_two_distances_retain_distinct_units_and_past_values() {
    let (root, mut data) = fixture();
    data["head"]["features"][0]["bins"] = Value::Null;
    let r = read(&root, &data);
    let facts = &r[DISTANCE]["found"];
    assert_eq!(
        facts[0]["item"], "items / weight / winter / kg / KS",
        "{}",
        r[DISTANCE]
    );
    assert_eq!(facts[0]["value"]["number"], 0.5);
    assert_eq!(facts[1]["item"], "items / weight / winter / kg / W1");
    assert_eq!(facts[1]["value"]["number"], 2.0);
    assert_eq!(facts[1]["before"][0]["value"]["number"], 0.0);
    assert_eq!(facts[0]["worse"], "no");
    assert_eq!(r[STABILITY]["outcome"], "unknown");
}

#[test]
fn a_simulated_boundary_uses_the_same_pool_and_a_tie_is_quiet() {
    let (root, mut data) = fixture();
    let r = read(&root, &data);
    let index = &r[STABILITY]["found"][0];
    assert_eq!(index["worse"], "only counted", "{}", r[STABILITY]);
    assert!(index["value"]["number"].as_f64().unwrap() > 2.0);
    assert!(index["text"].as_str().unwrap().contains("95"));
    let counts = &r[STABILITY]["test_runs"]["items / weight / winter / kg"];
    assert_eq!(counts["draws"], 200);
    assert_eq!(counts["seed"], 42);
    data["head"]["features"][0]["bins"]["boundary"] = json!([50, 50]);
    let quiet = read(&root, &data);
    assert_eq!(quiet[STABILITY]["found"][0]["worse"], "no");
}

#[test]
fn reject_impossible_samples_or_mismatched_comparisons() {
    let (root, data) = fixture();
    for (ptr, bad) in [
        ("/head/m", json!(0)),
        ("/head/count", json!(2)),
        ("/head/features/0/ks", json!(1.1)),
        ("/head/features/0/w1", json!(-1)),
        ("/head/features/0/w1", json!(0)),
        ("/bases/0/features/0/unit", json!("lb")),
        ("/bases/0/features/0/signature", json!("f".repeat(64))),
        ("/bases/0/reference", json!("summer")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy)[DISTANCE]["outcome"], "unknown", "{ptr}");
    }
}

#[test]
fn reject_bad_simulations_and_changed_bins() {
    let (root, data) = fixture();
    for (ptr, bad) in [
        ("/head/features/0/ks", json!(0.1)),
        ("/head/features/0/bins/current", json!([1, 100])),
        ("/head/features/0/bins/percentile", json!(100)),
        ("/head/features/0/bins/boundary", json!([51, 49])),
        ("/head/features/0/bins/seed", json!(9)),
        ("/bases/0/features/0/bins/scheme", json!("e".repeat(64))),
        ("/bases/0/features/0/bins/reference", json!([49, 51])),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy)[STABILITY]["outcome"], "unknown", "{ptr}");
    }
}
