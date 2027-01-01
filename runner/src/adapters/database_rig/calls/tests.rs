use super::{Reason, read};
use serde_json::{Value, json};

fn report() -> Value {
    let side = |rev: &str, high: u32| {
        json!({
            "revision":rev,"seed":17,"complete":true,"count":1,"entries":[
            {"name":"list","path":"src/a.rs","line":2,"channel":"sql","page_limit":8,"batch":true,
             "runs":[{"size":2,"returned":2,"complete":true,"calls":3},
                     {"size":6,"returned":6,"complete":true,"calls":high}]}]
        })
    };
    json!({"format":1,"producer":"sqlite","version":"3.55","complete":true,
        "head":side("tip",4),"bases":[side("old",3)]})
}

fn parse(data: &Value) -> Result<Vec<super::EvidenceFact>, Reason> {
    read(&data.to_string(), "file", "tip", &["old".into()])
}

#[test]
fn slope_uses_both_counts_and_both_sizes() {
    for (count, slope) in [(7, 1.0), (5, 0.5), (4, 0.25), (3, 0.0), (2, -0.25)] {
        let mut r = report();
        r["head"]["entries"][0]["runs"][1]["calls"] = json!(count);
        let facts = parse(&r).unwrap();
        assert_eq!((facts[0].value, facts[0].base), (slope, Some(0.0)));
    }
}

#[test]
fn incompatible_sizes_and_partially_observed_runs_never_give_rates() {
    for (pointer, value) in [
        ("/format", json!(0)),
        ("/producer", json!("")),
        ("/version", json!("")),
        ("/head/complete", json!(false)),
        ("/head/revision", json!("wrong")),
        ("/bases/0/count", json!(2)),
        ("/bases/0/seed", json!(1)),
        ("/bases/0/revision", json!("wrong")),
        ("/head/entries/0/channel", json!("service")),
        ("/head/entries/0/channel", json!("other")),
        ("/head/entries/0/runs/0/complete", json!(false)),
        ("/head/entries/0/runs/1/size", json!(2)),
        ("/head/entries/0/runs/1/returned", json!(2)),
        ("/head/entries/0/runs/1/calls", json!(-1)),
        ("/head/entries/0/page_limit", json!(6)),
        ("/head/entries/0/line", json!(0)),
        ("/head/entries/0/path", json!("../out")),
        ("/head/entries/0/runs", json!([])),
        ("/bases", json!([])),
    ] {
        let mut r = report();
        *r.pointer_mut(pointer).unwrap() = value;
        assert!(parse(&r).is_err(), "{pointer}");
    }
    let mut r = report();
    let run = &mut r["bases"][0]["entries"][0]["runs"][0];
    run["size"] = json!(1);
    run["returned"] = json!(1);
    assert_eq!(parse(&r).unwrap_err(), Reason::UnclearLink);
    let mut duplicate = report();
    let entry = duplicate["head"]["entries"][0].clone();
    duplicate["head"]["count"] = json!(2);
    duplicate["head"]["entries"]
        .as_array_mut()
        .unwrap()
        .push(entry);
    assert_eq!(parse(&duplicate).unwrap_err(), Reason::UnclearLink);
}
