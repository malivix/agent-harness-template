use super::*;
use serde_json::{Value, json};

fn history() -> Value {
    json!({"revision":"sample","complete":true,"count":2,"seed":7,"level":"serializable","name":"orders","path":"orders.sql","line":2,
        "transactions":[{"id":1,"reads":[["b",[]]],"appends":["a"]},{"id":2,"reads":[["a",[]]],"appends":["b"]}],
        "lists":[["a",[1]],["b",[2]]]})
}
fn classify(data: &Value) -> Result<&'static str, Reason> {
    let sample: History = serde_json::from_value(data.clone()).unwrap();
    let classes = Edges::infer(&sample, &sample.shape()?)?.classify(sample.count, sample.level)?;
    assert_eq!(classes.len(), 1);
    Ok(classes[0])
}

#[test]
fn the_weak_level_allows_skew_but_never_circular_reads_or_writes() {
    let mut sample = history();
    assert_eq!(classify(&sample), Ok("G2"));
    sample["transactions"].as_array_mut().unwrap().reverse();
    assert_eq!(classify(&sample), Ok("G2"));
    sample["level"] = json!("read_committed");
    assert_eq!(classify(&sample), Ok("none"));
    sample["transactions"][0]["reads"][0][1] = json!([1]);
    sample["transactions"][1]["reads"][0][1] = json!([2]);
    assert_eq!(classify(&sample), Ok("G1c"));
    sample["transactions"] =
        json!([{"id":1,"reads":[],"appends":["a","b"]},{"id":2,"reads":[],"appends":["a","b"]}]);
    sample["lists"] = json!([["a", [1, 2]], ["b", [2, 1]]]);
    assert_eq!(classify(&sample), Ok("G0"));
    sample["lists"][1][1] = json!([1, 2]);
    assert_eq!(classify(&sample), Ok("none"));
}

#[test]
fn repairing_a_separate_write_cycle_cannot_make_existing_skew_new() {
    let mut head = history();
    head["count"] = json!(4);
    for id in [3, 4] {
        head["transactions"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"reads":[],"appends":["c","d"]}));
    }
    head["lists"]
        .as_array_mut()
        .unwrap()
        .extend([json!(["c", [3, 4]]), json!(["d", [3, 4]])]);
    let mut old = head.clone();
    old["revision"] = json!("previous");
    old["lists"][3][1] = json!([4, 3]);
    let sample: History = serde_json::from_value(old.clone()).unwrap();
    let edges = Edges::infer(&sample, &sample.shape().unwrap()).unwrap();
    assert_eq!(
        edges.classify(sample.count, sample.level).unwrap(),
        ["G0", "G2"]
    );
    let text=json!({"format":1,"producer":"driver","version":"1","complete":true,"head":head,"bases":[old]}).to_string();
    let facts = read(
        &text,
        "report:run.isolation.json",
        "sample",
        &["previous".into()],
    )
    .unwrap();
    assert_eq!(facts[0].unit.as_deref(), Some("G2"));
    assert_eq!(facts[0].base, Some(1.0));
}

#[test]
fn a_reader_can_be_the_next_writer_but_cannot_read_its_future_append() {
    let mut sample = history();
    sample["transactions"][0]["reads"] = json!([["a", []]]);
    assert_eq!(classify(&sample), Ok("none"));
    sample["transactions"][0]["reads"] = json!([["a", [1]]]);
    assert_eq!(classify(&sample), Err(Reason::UnclearLink));
}

#[test]
fn incomplete_or_unmatched_lists_never_establish_isolation() {
    for (path, value) in [
        ("/complete", json!(false)),
        ("/count", json!(3)),
        ("/transactions/0/id", json!(2)),
        ("/transactions/1/reads", json!([["a", [2]]])),
        ("/lists/1/1", json!([])),
        ("/lists/0/1", json!([1, 1])),
        ("/lists/1/0", json!("a")),
        ("/transactions/0/appends", json!(["c"])),
        ("/transactions/1/appends", json!(["b", "b"])),
    ] {
        let mut sample = history();
        *sample.pointer_mut(path).unwrap() = value;
        assert!(classify(&sample).is_err(), "{path}");
    }
}
