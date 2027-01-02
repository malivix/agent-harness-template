use super::read;
use serde_json::{Value, json};

fn report() -> Value {
    let trial = |revision: &str| {
        json!({
            "revision":revision,"complete":true,"migrated":true,
            "seeded_rows":7,"migrated_rows":9,"count":1,
            "queries":[{"name":"amount","path":"orders.sql","line":2,"before":"fits","after":"invalid"}]
        })
    };
    json!({"format":1,"producer":"sqlite","version":"3.55","head":"new","complete":true,
        "trials":[trial("left"),trial("right")]})
}

fn parse(data: &Value) -> Result<Vec<super::EvidenceFact>, super::Reason> {
    read(
        &data.to_string(),
        "file",
        "new",
        &["right".to_owned(), "left".to_owned()],
    )
}

#[test]
fn each_old_caller_needs_its_own_control() {
    let mut data = report();
    data["trials"][1]["queries"][0]["before"] = json!("invalid");
    let facts = parse(&data).unwrap();
    assert_eq!(facts.len(), 2);
    assert_eq!(facts[0].unit.as_deref(), Some("unresolved"));
    assert_eq!(facts[1].value, 1.0);
    assert_ne!(facts[0].name, facts[1].name);
}

#[test]
fn neither_an_empty_store_nor_a_partial_upgrade_can_pass() {
    for (field, val) in [
        ("/format", json!(0)),
        ("/producer", json!("")),
        ("/version", json!("")),
        ("/head", json!("other")),
        ("/complete", json!(false)),
        ("/trials", json!([])),
        ("/trials/1/revision", json!("left")),
        ("/trials/0/complete", json!(false)),
        ("/trials/0/migrated", json!(false)),
        ("/trials/0/seeded_rows", json!(0)),
        ("/trials/0/migrated_rows", json!(0)),
        ("/trials/0/count", json!(0)),
        ("/trials/0/queries/0/name", json!("")),
        ("/trials/0/queries/0/path", json!("../orders")),
        ("/trials/0/queries/0/after", json!(null)),
        ("/trials/0/queries/0/line", json!(0)),
    ] {
        let mut data = report();
        *data.pointer_mut(field).unwrap() = val;
        assert!(parse(&data).is_err(), "{field}");
    }
    let mut data = report();
    let repeated = data["trials"][0]["queries"][0].clone();
    data["trials"][0]["count"] = json!(2);
    data["trials"][0]["queries"]
        .as_array_mut()
        .unwrap()
        .push(repeated);
    assert_eq!(parse(&data).unwrap_err(), super::Reason::UnclearLink);
}
