use super::{Value, configured, json, results};

const TOTALS: &str = "run.totals.json";
const ROW: &str = "cross-service-rule";
const PAIR: &str = "
[[store_total]]
name='paired'
fault='after_first'
settle_ms=2
left={store='orders',query='SELECT amount FROM entries'}
right={store='receipts',query='SELECT amount FROM entries'}
";
const QUERY: &str = "504e77017c20491263c09fe0b72c2daeecaef7a3ad2d69b387d9ee6734f237f1";

fn snapshot(revision: &str, tag: &str) -> Value {
    let run = |kind: &str, fault: Option<&str>| {
        json!({
        "id":format!("{tag}_{kind}"),"reset":true,"settled":true,
        "elapsed_ms":2,"triggered":fault,"values":[[3,4],[7]]})
    };
    json!({"revision":revision,"ready":true,"complete":true,"count":1,"seed":14,
        "entries":[{"name":"paired","fault":"after_first","settle_ms":2,
        "stores":[["orders",QUERY],["receipts",QUERY]],"control":run("control",None),
        "trial":run("trial",Some("after_first"))}]})
}
fn report(head: &str, base: &str) -> Value {
    json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(head,"now"),"bases":[snapshot(base,"old")]})
}

#[test]
fn an_unpaired_write_is_new_only_after_the_queue_has_settled() {
    let (root, head, base) = configured(TOTALS, PAIR);
    let mut data = report(&head, &base);
    let check = |d: &Value| results(&root, TOTALS, d, &["fast", "--ci", "--rerun"])[ROW].clone();
    assert_eq!(check(&data)["outcome"], "clear");
    data["head"]["entries"][0]["trial"]["values"][1] = json!([]);
    let bad = check(&data);
    assert_eq!(bad["found"][0]["item"], "paired / after_first", "{bad}");
    assert_eq!(bad["found"][0]["new"], "yes");
    data["bases"][0]["entries"][0]["trial"]["values"][1] = json!([7, 7]);
    assert_eq!(check(&data)["found"][0]["new"], "no");
    data["head"]["entries"][0]["trial"]["settled"] = json!(false);
    assert_eq!(check(&data)["outcome"], "unknown");
}

#[test]
fn an_incomplete_or_unrelated_control_cannot_decide_the_result() {
    let (root, head, base) = configured(TOTALS, PAIR);
    let data = report(&head, &base);
    for (field, wrong) in [
        ("/trial/elapsed_ms", json!(1)),
        ("/trial/triggered", json!(null)),
        ("/control/values/0", json!([6])),
        ("/trial/id", json!("now_control")),
        ("/stores/0/1", json!("0".repeat(64))),
        ("/trial/values/1", json!(null)),
    ] {
        let mut copy = data.clone();
        *copy["head"]["entries"][0].pointer_mut(field).unwrap() = wrong;
        let row = &results(&root, TOTALS, &copy, &["fast", "--ci", "--rerun"])[ROW];
        assert_eq!(row["outcome"], "unknown", "{field} {row}");
    }
}

#[test]
fn an_unsettled_base_cannot_prove_a_clean_comparison() {
    let (root, head, base) = configured(TOTALS, PAIR);
    let mut data = report(&head, &base);
    let check = |d: &Value| results(&root, TOTALS, d, &["fast", "--ci", "--rerun"])[ROW].clone();
    data["bases"][0]["entries"][0]["trial"]["settled"] = json!(false);
    let unresolved = check(&data);
    assert_eq!(unresolved["outcome"], "unknown", "{unresolved}");
    data["head"]["entries"][0]["trial"]["values"][1] = json!([]);
    let bad = check(&data);
    assert_eq!(bad["found"][0]["new"], "not known", "{bad}");
}
