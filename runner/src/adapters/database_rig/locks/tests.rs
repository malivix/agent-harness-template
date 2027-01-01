use super::*;
use serde_json::{Value, json};

fn report() -> Value {
    let tx = |id: u32, keys: &[&str]| {
        json!({"id":id,"operation":"reserve","path":"orders.sql","line":id,
        "locks":keys,"outcome":"committed"})
    };
    json!({"format":1,"producer":"driver","version":"1","revision":"new","complete":true,
        "store":"stock","granularity":"row","count":3,
        "transactions":[tx(1,&["a","b","a"]),tx(2,&["b","c"]),tx(3,&["c","a"])]})
}
fn run(data: &Value) -> Result<Vec<EvidenceFact>, Reason> {
    read(&data.to_string(), "report:run.lock-order.json", "new")
}
#[test]
fn three_writers_can_close_a_cycle_and_a_repeat_is_not_a_new_lock() {
    let mut data = report();
    let facts = run(&data).unwrap();
    assert_eq!(facts.len(), 2);
    assert_eq!(facts[0].name.as_deref(), Some("stock / a+b+c"));
    data["transactions"].as_array_mut().unwrap().reverse();
    assert_eq!(run(&data).unwrap()[0], facts[0]);
    data["transactions"][0]["locks"] = json!(["c"]);
    assert_eq!(run(&data).unwrap().len(), 1);
}

#[test]
fn repeated_failures_require_their_own_retry() {
    let mut data = report();
    let tx = &mut data["transactions"];
    tx[0]["outcome"] = json!("serialization");
    tx[1]["outcome"] = json!("deadlock");
    tx[1]["retry_of"] = json!(1);
    tx[2]["retry_of"] = json!(2);
    assert_eq!(run(&data).unwrap().len(), 2);
    data["transactions"][2]["retry_of"] = json!(1);
    assert_eq!(run(&data).unwrap_err(), Reason::UnclearLink);
}

#[test]
fn incomplete_or_unrelated_logs_are_unknown() {
    for (path, value) in [
        ("/complete", json!(false)),
        ("/revision", json!("old")),
        ("/count", json!(5)),
        ("/transactions/0/id", json!(2)),
        ("/transactions/1/outcome", json!("started")),
        ("/transactions/1/locks", json!([""])),
        ("/granularity", json!("mixed")),
        ("/transactions/1/operation", json!("unrelated operation")),
    ] {
        let mut data = report();
        *data.pointer_mut(path).unwrap() = value;
        assert!(run(&data).is_err(), "{path}");
    }
}
