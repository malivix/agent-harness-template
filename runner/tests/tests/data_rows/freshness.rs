use super::{Scratch, Value, configured_for, json, results};
const FILE: &str = "run.freshness.json";
const ROW: &str = "data-freshness";

fn fixture() -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", FILE, "");
    let snapshot = |rev: &str, age: u32| {
        json!({
         "revision":rev,"complete":true,"dataset":"items","schema":"f".repeat(64),"event":"updated",
         "partition":"region","clock_s":200_000,"rows":4,"count":2,"entries":[
         {"name":"east","rows":3,"valid":3,"latest_s":200_000-age,"maximum_s":3600,"closed":false},
         {"name":"west","rows":1,"valid":1,"latest_s":199_999,"maximum_s":3600,"closed":false}
        ]})
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
 "head":snapshot(&head,86400),"bases":[snapshot(&base,3600)]}),
    )
}
fn row(root: &std::path::Path, d: &Value) -> Value {
    results(
        root,
        FILE,
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )[ROW]
        .clone()
}
#[test]
fn each_partition_has_its_own_latest_event_and_limit() {
    let (root, mut data) = fixture();
    let reading = row(&root, &data);
    let east = &reading["found"][0];
    assert_eq!(east["item"], "items / east", "{reading}");
    assert_eq!(east["value"]["number"], 1440.0);
    assert_eq!(east["worse"], "only counted");
    assert_eq!(reading["found"][1]["worse"], "no");
    data["head"]["entries"][0]["closed"] = json!(true);
    let closed = row(&root, &data);
    assert_eq!(closed["found"][0]["worse"], "no", "{closed}");
    assert_eq!(closed["found"][0]["value"]["number"], 1440.0);
}
#[test]
fn a_future_event_or_missing_value_does_not_hide_another_partition() {
    let (root, mut data) = fixture();
    data["head"]["entries"][1]["latest_s"] = json!(200_001);
    let reading = row(&root, &data);
    assert_eq!(
        reading["open"].as_array().map(Vec::len),
        Some(1),
        "{reading}"
    );
    assert_eq!(reading["found"][0]["item"], "items / east");
    data["head"]["entries"][1]["latest_s"] = Value::Null;
    data["head"]["entries"][1]["valid"] = json!(0);
    assert_eq!(row(&root, &data)["open"].as_array().map(Vec::len), Some(1));
}
#[test]
fn require_matching_event_columns_clocks_and_partitions() {
    let (root, data) = fixture();
    for (ptr, bad) in [
        ("/head/clock_s", Value::Null),
        ("/head/rows", json!(5)),
        ("/head/entries/0/valid", json!(4)),
        ("/bases/0/entries/1/name", json!("south")),
        ("/bases/0/event", json!("loaded")),
        ("/bases/0/entries/0/maximum_s", json!(9000)),
        ("/head/entries/1/name", json!("east")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(row(&root, &copy)["outcome"], "unknown", "{ptr}");
    }
}
