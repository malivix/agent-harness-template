use super::*;
use serde_json::{Value, json};

fn report() -> Value {
    let snapshot = |revision: &str| {
        json!({"revision":revision,"complete":true,"count":1,"seed":7,"workers":2,"rounds":2,
        "entries":[{"store":"stock","name":"remaining","operation":"reserve","query_hash":"b".repeat(64),"path":"stock.rs","line":2,
        "control":[[2,0],[2,1]],"actual":[[2,0],[2,0]]}]})
    };
    json!({"format":1,"producer":"local","version":"1","complete":true,
        "head":snapshot("new"),"bases":[snapshot("second"),snapshot("first")]})
}

fn run(data: &Value) -> Result<Vec<EvidenceFact>, Reason> {
    read(
        &data.to_string(),
        "report:run.parallel.json",
        "new",
        &["first".into(), "second".into()],
    )
}

#[test]
fn the_control_must_fail_and_all_workers_must_finish_on_every_revision() {
    for (path, replacement) in [
        ("/head/entries/0/control", json!([[2, 0], [2, 0]])),
        ("/bases/1/entries/0/control", json!([[2, 0], [2, 0]])),
        ("/bases/0/entries/0/control", json!([[2, 1], [1, 1]])),
        ("/head/entries/0/actual", json!([[2, 1]])),
        ("/head/entries/0/actual", json!([[2, 1], [2, 2]])),
        ("/head/entries/0/query_hash", json!("c".repeat(64))),
        ("/bases/1/entries/0/operation", json!("restock")),
        ("/head/count", json!(0)),
        ("/head/complete", json!(false)),
        ("/bases/0/seed", json!(8)),
        ("/head/revision", json!("stale")),
        ("/head/workers", json!(1)),
        ("/bases/0/rounds", json!(1)),
    ] {
        let mut data = report();
        *data.pointer_mut(path).unwrap() = replacement;
        assert!(run(&data).is_err(), "{path}");
    }
}

#[test]
fn old_failures_follow_the_requested_order() {
    let mut data = report();
    data["bases"][0]["entries"][0]["actual"][0][1] = json!(1);
    let facts = run(&data).unwrap();
    let result: ConcurrentRuns = serde_json::from_str(facts[0].text.as_ref().unwrap()).unwrap();
    assert_eq!(result.prior, [false, true]);
    assert_eq!(result.detected, 1);
    assert_eq!(result.violations, 0);
}
