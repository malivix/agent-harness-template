//! The same declaration and compiler settings must hold on each side.
use super::{Reason, load};
use crate::fixture::Fixture;
use serde_json::{Value, json};

fn report() -> Value {
    let check = |revision: &str, outcome: &str| {
        json!({
            "build":{"manifest":"web/package.json","target":"ES2020","options":["strict"]},
            "compiler":"tsc","version":"6.0.3","settings_sha256":"a".repeat(64),
            "revision":revision,"outcome":outcome
        })
    };
    json!({"head":"head","bases":["a","b"],"format":1,"producer":"target-builds/1","complete":true,
        "checks":[check("b","failed"),check("head","failed"),check("a","passed")]})
}
fn read(temp: &Fixture, doc: &Value) -> Result<(u64, Vec<u64>), Reason> {
    temp.write("targets.json", &doc.to_string());
    load(temp.root(), "head", &["a".into(), "b".into()])?
        .remove("web/package.json@ES2020[strict]")
        .ok_or(Reason::ItemLeftOut)?
}
#[test]
fn failures_at_each_base_keep_the_requested_order() {
    let temp = Fixture::new("target-compiler");
    assert_eq!(read(&temp, &report()), Ok((1, vec![0, 1])));
}
#[test]
fn absent_tools_and_failed_invocations_are_not_compiler_rejections() {
    let temp = Fixture::new("target-tools");
    for (outcome, why) in [
        ("unavailable", Reason::ToolAbsent),
        ("error", Reason::ToolFailed),
    ] {
        let mut data = report();
        data["checks"][1]["outcome"] = json!(outcome);
        assert_eq!(read(&temp, &data), Err(why));
    }
}
#[test]
fn incomplete_or_incompatible_matrix_cannot_claim_success() {
    let temp = Fixture::new("target-pairing");
    for (field, val) in [
        ("compiler", json!("go")),
        ("version", json!("latest")),
        ("settings_sha256", json!("invalid")),
        ("revision", json!("head")),
        ("outcome", json!("timed-out")),
    ] {
        let mut data = report();
        data["checks"][0][field] = val;
        assert!(read(&temp, &data).is_err(), "{field}");
    }
    let mut data = report();
    data["checks"].as_array_mut().unwrap().pop();
    assert_eq!(read(&temp, &data), Ok((1, vec![2, 1])));
    data = report();
    data["complete"] = json!(false);
    assert_eq!(read(&temp, &data), Err(Reason::UnknownForm));
}

#[test]
fn the_current_result_survives_an_uncomparable_base() {
    let dir = Fixture::new("targets-missing-base");
    for (field, val, code) in [
        ("outcome", "unavailable", 3),
        ("outcome", "error", 4),
        ("version", "5.8.0", 5),
    ] {
        let mut data = report();
        data["checks"][0][field] = json!(val);
        assert_eq!(read(&dir, &data), Ok((1, vec![0, code])));
    }
    let mut doc = report();
    doc["producer"] = json!("unsupported");
    assert_eq!(read(&dir, &doc), Err(Reason::UnknownForm));
}
