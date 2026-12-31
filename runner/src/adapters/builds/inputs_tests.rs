use super::Reason;
use crate::fixture::Fixture;
use serde_json::{Value, json};

fn record() -> Value {
    let one = |revision: &str| json!({"revision":revision,"step":"pack","settings_sha256":"a".repeat(64),"observation":{"kind":"reads","used":["version.txt"]}});
    json!({"format":1,"producer":"build-inputs/1","complete":true,"head":"head","bases":["a","b"],"checks":[one("a"),one("head"),one("b")]})
}
fn read(temp: &Fixture, record: &Value) -> Result<String, Reason> {
    temp.write("inputs.json", &record.to_string());
    super::inputs::load(temp.root(), "head", &["a".into(), "b".into()])?
        .remove("pack")
        .unwrap()
}
#[test]
fn the_same_step_must_have_comparable_complete_builds() {
    let temp = Fixture::new("input-steps");
    for (field, val) in [
        ("revision", json!("a")),
        ("settings_sha256", json!("b".repeat(64))),
        ("step", json!("other")),
        ("observation", json!({"kind":"partial","used":[]})),
    ] {
        let mut report = record();
        report["checks"][2][field] = val;
        assert!(read(&temp, &report).is_err(), "{field}");
    }
    let mut report = record();
    report["complete"] = json!(false);
    assert_eq!(read(&temp, &report), Err(Reason::UnknownForm));
}
#[test]
fn ordered_records_keep_the_head_first_and_refuse_pending_writes() {
    let temp = Fixture::new("input-order");
    let mut report = record();
    report["checks"][1]["observation"]["used"] = json!([]);
    let text = read(&temp, &report).unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data[0]["used"], json!([]));
    assert_eq!(data[1]["used"], json!(["version.txt"]));
    temp.write("inputs.pending", "pending");
    assert_eq!(read(&temp, &report), Err(Reason::NotRecorded));
}
