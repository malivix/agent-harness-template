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
fn exchanging_equal_sized_samples_does_not_break_a_tie() {
    let (root, mut data) = fixture();
    for path in ["/head", "/bases/0"] {
        let run = data.pointer_mut(path).unwrap();
        run["n"] = json!(70);
        run["m"] = json!(70);
        let bins = &mut run["features"][0]["bins"];
        bins["seed"] = json!(0);
        bins["draws"] = json!(100);
        bins["reference"] = json!([40, 30]);
        bins["current"] = json!([40, 30]);
        bins["boundary"] = json!([40, 30]);
    }
    let head = &mut data["head"]["features"][0];
    head["bins"]["current"] = json!([29, 41]);
    head["bins"]["boundary"] = json!([29, 41]);
    head["ks"] = json!(11.0 / 70.0);
    head["w1"] = json!(44.0 / 70.0);
    let r = read(&root, &data);
    assert_eq!(r[STABILITY]["found"][0]["worse"], "no", "{}", r[STABILITY]);
}

#[test]
fn moving_the_same_terms_between_bins_preserves_a_tie() {
    let (root, mut data) = fixture();
    for path in ["/head", "/bases/0"] {
        let run = data.pointer_mut(path).unwrap();
        run["n"] = json!(2);
        run["m"] = json!(8);
        let feature = &mut run["features"][0];
        feature["ks"] = json!(1.0);
        feature["w1"] = json!(2.5);
        let bins = &mut feature["bins"];
        bins["seed"] = json!(0);
        bins["draws"] = json!(100);
        bins["reference"] = json!([0, 0, 0, 0, 2]);
        bins["current"] = json!([2, 2, 2, 2, 0]);
        bins["boundary"] = json!([0, 2, 0, 0, 0]);
    }
    let r = read(&root, &data);
    assert_eq!(r[STABILITY]["found"][0]["worse"], "no", "{}", r[STABILITY]);
}

#[test]
fn scheduled_profile_keeps_both_distances_for_eleven_features() {
    scheduled_features(11);
}

#[test]
fn scheduled_profile_handles_the_largest_supported_inventory() {
    scheduled_features(128);
}

fn scheduled_features(count: usize) {
    let (root, mut data) = fixture();
    let gates = root.join("harness/gates.toml");
    let steps = std::fs::read_to_string(&gates).unwrap();
    std::fs::write(&gates, steps.replace("[[fast]]", "[[scheduled]]")).unwrap();
    let quality = root.join("harness/quality.toml");
    let rows = std::fs::read_to_string(&quality).unwrap();
    std::fs::write(
        &quality,
        rows.replacen("tier = \"fast\"", "tier = \"scheduled\"", 2),
    )
    .unwrap();
    for path in ["/head", "/bases/0"] {
        let run = data.pointer_mut(path).unwrap();
        run["count"] = json!(count);
        let mut feature = run["features"][0].clone();
        feature["bins"] = Value::Null;
        run["features"] = Value::Array(
            (0..count)
                .map(|i| {
                    feature["name"] = json!(format!("{}_{}", "x".repeat(80), i));
                    feature.clone()
                })
                .collect(),
        );
    }
    let run = || results(&root, FILE, &data, &["scheduled", "--rerun"]);
    let first = run();
    assert_eq!(
        first[DISTANCE]["found"].as_array().map(Vec::len),
        Some(count * 2),
        "{}",
        first[DISTANCE]
    );
    let path = root.join(".harness/ledger/value.jsonl");
    let actual = std::fs::read_to_string(&path).unwrap();
    let entry: Value = serde_json::from_str(&actual).unwrap();
    let saved = entry["values"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v[0] == DISTANCE)
        .count();
    assert_eq!(saved, count * 2);
    // Reuse the recorded values in this disposable project to exercise the history reader.
    std::fs::write(&path, actual.repeat(20)).unwrap();
    let next = run();
    assert_eq!(
        next[DISTANCE]["found"].as_array().map(Vec::len),
        Some(count * 2),
        "{}",
        next[DISTANCE]["why"]
    );
    for reading in next[DISTANCE]["found"].as_array().unwrap() {
        assert!(
            reading["text"].as_str().unwrap().contains("change +0.0000"),
            "{reading}"
        );
    }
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
