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

#[test]
fn setup_records_cannot_answer_a_read_request_or_switch_images() {
    let temp = Fixture::new("setup-identity");
    let mut report = record();
    report["producer"] = json!("setup-runs/1");
    for check in report["checks"].as_array_mut().unwrap() {
        check["observation"] = json!({"kind":"setup","changes":["changed:config"],"image_sha256":"a".repeat(64),"counts":[1,1]});
    }
    let read_setup = |data: &Value| {
        temp.write("setup.json", &data.to_string());
        super::inputs::setup(temp.root(), "head", &["a".into(), "b".into()])?
            .remove("pack")
            .unwrap()
    };
    read_setup(&report).unwrap();
    report["checks"][0]["observation"]["image_sha256"] = json!("b".repeat(64));
    assert_eq!(read_setup(&report), Err(Reason::UnclearLink));
    report["producer"] = json!("build-inputs/1");
    read(&temp, &report).unwrap_err();
}

#[test]
fn plans_require_a_consistent_producer_and_a_known_action() {
    let temp = Fixture::new("plans");
    let mut report = record();
    report["producer"] = json!("plan-changes/1");
    for check in report["checks"].as_array_mut().unwrap() {
        check["observation"] = json!({"kind":"plan","context_sha256":"a".repeat(64),"changes":[]});
    }
    let read_plan = |data: &Value| {
        temp.write("plans.json", &data.to_string());
        super::inputs::plans(temp.root(), "head", &["a".into(), "b".into()])?
            .remove("pack")
            .unwrap()
    };
    read_plan(&report).unwrap();
    let mut mismatch = report.clone();
    mismatch["checks"][0]["observation"]["context_sha256"] = json!("c".repeat(64));
    assert_eq!(read_plan(&mismatch), Err(Reason::UnclearLink));
    report["checks"][0]["observation"]["changes"] = json!([format!(
        "future:terraform.io/builtin/terraform/terraform_data:{}",
        "a".repeat(64)
    )]);
    assert_eq!(read_plan(&report), Err(Reason::UnknownForm));
    report["producer"] = json!("setup-runs/1");
    assert_eq!(read_plan(&report), Err(Reason::UnknownForm));
}

#[test]
fn drift_reports_need_matching_scopes_and_a_current_window() {
    let temp = Fixture::new("drift");
    let mut report = record();
    report["producer"] = json!("refresh/1");
    for item in report["checks"].as_array_mut().unwrap() {
        item["observation"] = json!({"kind":"drift","observed":1,"until":4_102_444_800_u64,"context_sha256":"b".repeat(64),"listed":true,"changes":[]});
    }
    let read_drift = |doc: &Value| {
        temp.write("drift.json", &doc.to_string());
        super::inputs::drift(temp.root(), "head", &["a".into(), "b".into()])?
            .remove("pack")
            .unwrap()
    };
    read_drift(&report).unwrap();
    for (field, val) in [
        ("until", json!(2)),
        ("observed", json!(4_102_444_801_u64)),
        ("context_sha256", json!("c".repeat(64))),
        ("changes", json!(["bad"])),
    ] {
        let mut bad = report.clone();
        bad["checks"][0]["observation"][field] = val;
        assert!(read_drift(&bad).is_err(), "{field}");
    }
}
