use super::{EvidenceFact, Reason, Statistic, read};
use serde_json::{Value, json};

fn series(revision: &str, total: u32, valid: u32) -> Value {
    let events: Vec<_> = (0..60)
        .map(|id| json!([id, 0, 1, total, id < valid]))
        .collect();
    let runs: Vec<_> = (1..=6)
        .map(|pair| json!({"pair":pair,"complete":true,"events":events}))
        .collect();
    json!({"revision":revision,"runs":runs})
}

fn workload() -> Value {
    json!({"format":1,"producer":"example","version":"1","operation":"alpha","complete":true,
        "host":"local","build":"debug","seed":1,"period_us":100,"count":60,"window_us":1_000_000,
        "dispatch_limit_us":1,"head":series("now",100,58),
        "bases":[series("last",50,60),series("other",150,56)]})
}

fn collect(row: &str, data: &Value) -> Result<Vec<EvidenceFact>, Reason> {
    read(
        row,
        &data.to_string(),
        "run",
        "now",
        &["other".into(), "last".into()],
    )
}

fn summary(fact: &EvidenceFact) -> Statistic {
    serde_json::from_str(fact.text.as_ref().unwrap()).unwrap()
}

#[test]
fn compare_paired_ranks_with_every_base_and_require_a_latency_target_for_rates() {
    let mut data = workload();
    for path in ["/head", "/bases/0", "/bases/1"] {
        let runs = data.pointer_mut(path).unwrap()["runs"]
            .as_array_mut()
            .unwrap();
        for run in runs {
            let pair = run["pair"].as_u64().unwrap();
            for event in run["events"].as_array_mut().unwrap() {
                event[3] = json!(event[3].as_u64().unwrap() + pair);
            }
        }
    }
    data["bases"][0]["runs"].as_array_mut().unwrap().reverse();
    let latency = collect("latency-percentile", &data).unwrap();
    assert_eq!(
        summary(&latency[0]).paired,
        vec![[-50.0, -50.0], [50.0, 50.0]]
    );
    assert_eq!(collect("throughput", &data), Err(Reason::NothingDeclared));
    data["p95_us"] = json!(156);
    let rate = collect("throughput", &data).unwrap();
    assert_eq!(summary(&rate[0]).paired, vec![[2.0, 2.0], [-2.0, -2.0]]);
    data["p99_us"] = json!(200);
    assert_eq!(collect("throughput", &data), Err(Reason::TooFewValues));
}

#[test]
fn a_meter_must_cover_all_pairs_and_both_sides() {
    let mut data = workload();
    let meter = json!({"steady":true,"window_us":1_000_000,"active_us":6000,"finished":60});
    data["head"]["runs"][0]["flow"] = meter.clone();
    assert_eq!(collect("latency-percentile", &data), Err(Reason::ReportCut));
    for run in data["head"]["runs"].as_array_mut().unwrap() {
        run["flow"] = meter.clone();
    }
    assert_eq!(
        collect("latency-percentile", &data),
        Err(Reason::UnclearLink)
    );
}

#[test]
fn the_end_is_exclusive_and_a_later_reply_still_counts_for_latency() {
    let mut data = workload();
    data["bases"] = json!([]);
    data["p95_us"] = json!(100);
    data["minimum_per_s"] = json!(57);
    for run in data["head"]["runs"].as_array_mut().unwrap() {
        run["events"][0][3] = json!(1_000_000);
    }
    let rate = collect("throughput", &data).unwrap();
    assert_eq!(rate[0].value.to_bits(), 57.0_f64.to_bits());
    for run in data["head"]["runs"].as_array_mut().unwrap() {
        for i in 1..4 {
            run["events"][i][3] = json!(1_000_000);
        }
    }
    assert_eq!(collect("throughput", &data), Err(Reason::Undefined));
}

#[test]
fn bad_recordings_never_produce_a_percentile() {
    for (key, value) in [
        ("/complete", json!(false)),
        ("/host", json!("")),
        ("/producer", json!("")),
        ("/period_us", json!(0)),
        ("/count", json!(59)),
        ("/head/revision", json!("wrong")),
        ("/head/runs/0/pair", json!(2)),
        ("/bases/1/revision", json!("other2")),
        ("/head/runs/0/events/0/0", json!(1)),
        ("/head/runs/0/events/0/2", json!(200)),
        ("/head/runs/0/complete", json!(false)),
        ("/head/runs/1/events", json!([])),
    ] {
        let mut data = workload();
        *data.pointer_mut(key).unwrap() = value;
        assert!(collect("latency-percentile", &data).is_err(), "{key}");
    }
}
