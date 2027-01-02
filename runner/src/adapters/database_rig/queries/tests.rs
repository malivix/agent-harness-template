use super::read;
use serde_json::{Value, json};

fn report() -> Value {
    let snapshot = |revision: &str, result: &str| {
        json!({
            "revision":revision,"migrated":true,"complete":true,"count":1,
            "queries":[{"name":"orders","path":"src/main.rs","line":2,"result":result}]
        })
    };
    json!({"format":1,"producer":"sqlite","version":"3.55","complete":true,
        "head":snapshot("new","invalid"),"bases":[snapshot("left","fits"),snapshot("right","unknown")]})
}

#[test]
fn keep_the_requested_order_and_distinguish_absent_from_unknown() {
    let mut data = report();
    data["bases"][0]["queries"][0]["name"] = json!("elsewhere");
    let facts = read(
        &data.to_string(),
        "report:run.prepared.json",
        "new",
        &["right".into(), "left".into()],
    )
    .unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(
        facts[0].text.as_deref(),
        Some(r#"["invalid",["unknown",null]]"#)
    );
}

#[test]
fn no_partial_inventory_or_failed_migration_can_establish_a_comparison() {
    let parse = |data: &Value| {
        read(
            &data.to_string(),
            "file",
            "new",
            &["right".into(), "left".into()],
        )
    };
    for (field, value) in [
        ("/format", json!(0)),
        ("/producer", json!("")),
        ("/version", json!("")),
        ("/complete", json!(false)),
        ("/head/migrated", json!(false)),
        ("/head/count", json!(0)),
        ("/head/complete", json!(false)),
        ("/head/revision", json!("wrong")),
        ("/head/queries/0/path", json!("../orders")),
        ("/head/queries/0/line", json!(0)),
        ("/head/queries/0/result", json!("omitted")),
        ("/head/queries/0/name", json!("")),
        ("/bases", json!([])),
        ("/bases/0/revision", json!("wrong")),
        ("/bases/0/revision", json!("right")),
        ("/bases/1/migrated", json!(false)),
        ("/bases/1/count", json!(2)),
        ("/bases/1/complete", json!(false)),
    ] {
        let mut data = report();
        *data.pointer_mut(field).unwrap() = value;
        assert!(parse(&data).is_err(), "{field}");
    }
    let mut r = report();
    let duplicate = r["head"]["queries"][0].clone();
    r["head"]["queries"].as_array_mut().unwrap().push(duplicate);
    r["head"]["count"] = json!(2);
    assert_eq!(parse(&r).unwrap_err(), super::Reason::UnclearLink);
    for bad in ["", "{", "null"] {
        assert_eq!(
            read(bad, "file", "new", &["right".into(), "left".into()]).unwrap_err(),
            super::Reason::UnknownForm
        );
    }
}
