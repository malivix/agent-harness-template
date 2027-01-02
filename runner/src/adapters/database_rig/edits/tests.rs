use super::{Reason, read};
use serde_json::{Value, json};

fn report() -> Value {
    json!({"format":1,"producer":"sqlite","version":"3.55","complete":true,
        "head":{"revision":"tip","complete":true,"count":1,"queries":[{
            "name":"lookup","path":"orders.sql","line":2,"identity":"a".repeat(64),"count":1,
            "edits":[{"operator":"join","site":12,"outcome":"survived","reached":1,"rerun":1}]
        }]},
        "bases":[{"revision":"old","complete":true,"count":0,"queries":[]}]})
}

fn parse(data: &Value) -> Result<Vec<super::EvidenceFact>, Reason> {
    read(&data.to_string(), "file", "tip", &["old".into()])
}

#[test]
fn an_edit_must_have_a_distinct_site_and_a_complete_test_record() {
    for (field, val) in [
        ("/format", json!(0)),
        ("/producer", json!("")),
        ("/version", json!("")),
        ("/head/complete", json!(false)),
        ("/head/revision", json!("old")),
        ("/bases", json!([])),
        ("/bases/0/count", json!(1)),
        ("/bases/0/revision", json!("wrong")),
        ("/head/queries/0/path", json!("../out")),
        ("/head/queries/0/identity", json!("x")),
        ("/head/queries/0/count", json!(2)),
        ("/head/queries/0/edits/0/site", json!(0)),
        ("/head/queries/0/edits/0/outcome", json!("equivalent")),
        ("/head/queries/0/edits/0/outcome", json!("unreached")),
        ("/head/queries/0/edits/0/reached", json!(0)),
        ("/head/queries/0/edits/0/rerun", json!(0)),
    ] {
        let mut r = report();
        *r.pointer_mut(field).unwrap() = val;
        assert!(parse(&r).is_err(), "{field}");
    }
    let mut data = report();
    let q = &mut data["head"]["queries"][0];
    q["count"] = json!(2);
    let repeated = q["edits"][0].clone();
    q["edits"].as_array_mut().unwrap().push(repeated);
    assert_eq!(parse(&data).unwrap_err(), Reason::UnclearLink);
}

#[test]
fn a_query_known_to_any_base_must_not_earn_a_new_credit() {
    let mut data = report();
    let mut old = data["head"].clone();
    old["revision"] = json!("other");
    old["queries"][0]["count"] = json!(0);
    old["queries"][0]["edits"] = json!([]);
    data["bases"].as_array_mut().unwrap().push(old.clone());
    let both = |input: &Value| {
        read(
            &input.to_string(),
            "file",
            "tip",
            &["other".into(), "old".into()],
        )
    };
    assert_eq!(both(&data).unwrap_err(), Reason::UnclearLink);
    data["head"]["queries"] = old["queries"].clone();
    assert_eq!(both(&data).unwrap(), []);
    data["head"]["queries"][0]["identity"] = json!("b".repeat(64));
    let facts = both(&data).unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].text.as_deref(), Some("[0,0,0,0,0]"));
}
