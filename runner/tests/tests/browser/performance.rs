use super::{Value, hit, json, read, reports};

const VITALS: &str = "web-vitals";
const LIGHTHOUSE: &str = "lighthouse-score";

fn visits(gap: u32) -> Value {
    let views=(0..5).map(|i|json!({"lcp_ms":2200+100*i,"interactions":[[1,30],[1,170+i*10],[2,50]],"shifts":[[0,0.1,false],[gap,0.15,false],[1200,0.8,true]]})).collect::<Vec<_>>();
    json!({"source":"lab","device":"desktop","count":5,"views":views})
}
#[test]
fn separate_session_windows_exclude_recent_input_and_use_ranked_views() {
    let file = "run.vitals.json";
    let (root, mut d) = reports(file, visits(999), visits(1000));
    let r = read(&root, file, &d);
    let shift = hit(&r[VITALS], "home / lab desktop CLS");
    assert_eq!(shift["value"]["number"], 0.25);
    assert_eq!(shift["before"][0]["value"]["number"], 0.15);
    assert_eq!(
        hit(&r[VITALS], "home / lab desktop LCP ms")["value"]["number"],
        2500.0
    );
    let inp = hit(&r[VITALS], "home / lab desktop INP ms");
    assert_eq!(inp["value"]["number"], 200.0);
    assert_eq!(inp["worse"], "no");
    d["head"]["states"][0]["observation"]["device"] = json!("mobile");
    assert_eq!(read(&root, file, &d)[VITALS]["outcome"], "unknown");
}
#[test]
fn a_missing_interaction_is_not_instant() {
    let file = "run.vitals.json";
    let (root, mut d) = reports(file, visits(999), visits(999));
    for v in d["head"]["states"][0]["observation"]["views"]
        .as_array_mut()
        .unwrap()
    {
        v["interactions"] = json!([]);
    }
    let r = read(&root, file, &d);
    hit(&r[VITALS], "home / lab desktop CLS");
    assert_eq!(r[VITALS]["found"].as_array().map(Vec::len), Some(2));
    assert!(r[VITALS]["open"].as_array().is_some_and(|o| !o.is_empty()));
}
fn lighthouse(value: u32) -> Value {
    let mut audits = json!({});
    for (name, reading, unit) in [
        ("total-blocking-time", value, "millisecond"),
        ("first-contentful-paint", 800, "millisecond"),
        ("speed-index", 1000, "millisecond"),
        ("largest-contentful-paint", 1400, "millisecond"),
        ("cumulative-layout-shift", 0, "unitless"),
    ] {
        audits[name] = json!({"id":name,"numericValue":reading,"numericUnit":unit,"scoreDisplayMode":"numeric","score":if name=="total-blocking-time"{0.5}else{1.0}});
    }
    json!({"lighthouseVersion":"13.7.0","categories":{"performance":{"score":0.85}},"audits":audits})
}
#[test]
fn repeated_shifts_exactly_on_the_good_boundary_are_not_over_it() {
    let file = "run.vitals.json";
    let mut now = visits(1000);
    for v in now["views"].as_array_mut().unwrap() {
        v["shifts"] = Value::Array((0..25).map(|i| json!([i * 100, 0.004, false])).collect());
    }
    let (root, d) = reports(file, now, visits(1000));
    let rows = read(&root, file, &d);
    let cls = hit(&rows[VITALS], "home / lab desktop CLS");
    assert_eq!(cls["value"]["number"], 0.1);
    assert_eq!(cls["worse"], "no");
}
#[test]
fn mixed_shifts_tie_at_one_tenth_but_a_real_increase_is_visible() {
    let file = "run.vitals.json";
    let (root, mut d) = reports(file, visits(1000), visits(1000));
    for (end, expected) in [(0.007, 0.1), (0.007_001, 0.100_001)] {
        for v in d["head"]["states"][0]["observation"]["views"]
            .as_array_mut()
            .unwrap()
        {
            v["shifts"] = json!([
                [0, 0.001, false],
                [100, 0.007, false],
                [200, 0.085, false],
                [300, end, false]
            ]);
        }
        for v in d["bases"][0]["states"][0]["observation"]["views"]
            .as_array_mut()
            .unwrap()
        {
            v["shifts"] = json!([]);
        }
        let rows = read(&root, file, &d);
        let cls = hit(&rows[VITALS], "home / lab desktop CLS");
        assert_eq!(cls["value"]["number"], expected);
        assert_eq!(
            cls["worse"],
            if expected > 0.1 { "only counted" } else { "no" }
        );
    }
}
#[test]
fn history_belongs_to_the_same_browser_and_viewport() {
    check_history(1);
}
#[test]
fn keep_all_six_metrics_for_four_states() {
    check_history(4);
}
#[test]
fn keep_all_six_metrics_for_the_maximum_number_of_states() {
    check_history(128);
}
fn check_history(count: usize) {
    let file = "run.lighthouse.json";
    let (root, mut d) = reports(file, lighthouse(2000), lighthouse(40));
    super::super::schedule_reports(&root);
    for side in ["/head", "/bases/0"] {
        let states = &mut d.pointer_mut(side).unwrap()["states"];
        let mut first = states[0].clone();
        *states = Value::Array(
            (0..count)
                .map(|i| {
                    first["state"] = json!(format!("{}_{i}", "x".repeat(115)));
                    first.clone()
                })
                .collect(),
        );
    }
    let run = |reports: &Value| super::results(&root, file, reports, &["scheduled", "--rerun"]);
    let first = run(&d);
    assert_eq!(
        first[LIGHTHOUSE]["found"].as_array().map(Vec::len),
        Some(count * 6),
        "{}",
        first[LIGHTHOUSE]
    );
    let path = root.join(".harness/ledger/value.jsonl");
    let actual = std::fs::read_to_string(&path).unwrap();
    assert!(actual.len() * 20 < 1 << 20);
    std::fs::write(&path, actual.repeat(20)).unwrap();
    let check = |rows: &Value| {
        rows[LIGHTHOUSE]["found"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["text"].as_str().unwrap().contains("change +0.0000"))
            .count()
    };
    assert_eq!(check(&run(&d)), count * 6);
    for side in ["/head", "/bases/0"] {
        d.pointer_mut(side).unwrap()["viewport"] = json!([320, 640]);
    }
    assert_eq!(check(&run(&d)), 0);
}
#[test]
fn the_aggregate_cannot_replace_a_skipped_audit() {
    let file = "run.lighthouse.json";
    let (root, mut d) = reports(file, lighthouse(2000), lighthouse(40));
    let rows = read(&root, file, &d);
    let metric = hit(
        &rows[LIGHTHOUSE],
        "home / chromium_159 640x480@1 / 13.7.0 / TBT ms",
    );
    assert_eq!(metric["value"]["number"], 2000.0);
    assert_eq!(metric["before"][0]["value"]["number"], 40.0);
    assert_eq!(
        hit(
            &rows[LIGHTHOUSE],
            "home / chromium_159 640x480@1 / 13.7.0 / performance"
        )["value"]["number"],
        85.0
    );
    d["head"]["states"][0]["observation"]["audits"]["total-blocking-time"]["scoreDisplayMode"] =
        json!("notApplicable");
    assert_eq!(read(&root, file, &d)[LIGHTHOUSE]["outcome"], "unknown");
}
