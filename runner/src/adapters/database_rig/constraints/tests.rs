use super::{Reason, read};
use serde_json::{Value, json};

fn pair() -> Value {
    json!({"format":1,"producer":"sqlite","version":"3.46.1","path":"orders.sql",
        "head":{"revision":"tip","complete":true,"count":2,"rules":["id","quantity"]},
        "bases":[{"revision":"old","complete":true,"count":1,"rules":["id"]}],
        "complete":true,"tests":[{"rule":"quantity","line":3,"valid":"accepted",
            "invalid":"accepted","rolled_back":[true,true]}]})
}

fn parse(r: &Value) -> Result<Vec<super::EvidenceFact>, Reason> {
    read(
        &r.to_string(),
        "report:run.constraints.json",
        "tip",
        &["old".into()],
    )
}

#[test]
fn the_bad_row_must_be_refused_by_the_new_rule_itself() {
    let mut r = pair();
    let one = parse(&r).unwrap().pop().unwrap();
    assert_eq!((one.unit, one.value, one.base), (None, 1.0, Some(0.0)));
    r["tests"][0]["invalid"] = json!({"refused":"quantity"});
    assert_eq!(parse(&r).unwrap()[0].value, 0.0);
    r["tests"][0]["invalid"] = json!({"refused":"id"});
    assert_eq!(parse(&r).unwrap()[0].unit.as_deref(), Some("unresolved"));
    r["tests"][0]["valid"] = json!({"refused":"quantity"});
    r["tests"][0]["invalid"] = json!("accepted");
    assert_eq!(parse(&r).unwrap()[0].unit.as_deref(), Some("unresolved"));
}

#[test]
fn no_missing_or_misleading_pair_can_clear_the_inventory() {
    for (field, value) in [
        ("/format", json!(2)),
        ("/producer", json!("")),
        ("/version", json!("")),
        ("/path", json!("../orders.sql")),
        ("/complete", json!(false)),
        ("/head/complete", json!(false)),
        ("/head/revision", json!("elsewhere")),
        ("/head/count", json!(3)),
        ("/head/rules", json!(["id", "id"])),
        ("/bases", json!([])),
        ("/bases/0/complete", json!(false)),
        ("/bases/0/revision", json!("earlier")),
        ("/bases/0/count", json!(0)),
        ("/tests", json!([])),
        ("/tests/0/line", json!(0)),
        ("/tests/0/rule", json!("id")),
        ("/tests/0/invalid", json!({"refused":"missing"})),
        ("/tests/0/rolled_back", json!([true, false])),
    ] {
        let mut r = pair();
        *r.pointer_mut(field).unwrap() = value;
        assert!(parse(&r).is_err(), "{field}");
    }
    let mut r = pair();
    let duplicate = r["tests"][0].clone();
    r["tests"].as_array_mut().unwrap().push(duplicate);
    assert_eq!(parse(&r).unwrap_err(), Reason::UnclearLink);
    let mut missing = pair();
    missing["tests"][0]
        .as_object_mut()
        .unwrap()
        .remove("invalid");
    assert_eq!(parse(&missing).unwrap_err(), Reason::UnknownForm);
    for text in ["{", ""] {
        assert_eq!(
            read(text, "item", "tip", &["old".into()]).unwrap_err(),
            Reason::UnknownForm
        );
    }
}

#[test]
fn a_constraint_at_any_merge_base_is_old_even_when_inputs_are_reordered() {
    let mut r = pair();
    let bases = ["old".into(), "second".into()];
    r["bases"] =
        json!([{"revision":"second","complete":true,"count":1,"rules":["quantity"]},r["bases"][0]]);
    r["tests"] = json!([]);
    assert_eq!(
        read(&r.to_string(), "item", "tip", &bases).unwrap(),
        Vec::new()
    );
    r["bases"][0]["revision"] = json!("old");
    assert_eq!(
        read(&r.to_string(), "item", "tip", &bases).unwrap_err(),
        Reason::OtherTree
    );
}
