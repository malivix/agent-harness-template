use super::Scratch;
use super::service::{configured_for, results};
use serde_json::{Value, json};
use std::path::Path;

const REPORT: &str = "run.data-rows.json";
const RULES: &str = "broken-data-rules";
const FILLED: &str = "iso-25012-data-quality";
const G3: &str = "functional-dependency-g3";

fn setup() -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", REPORT, "");
    let snapshot = |revision: &str, bad: u32| {
        json!({
        "revision":revision,"complete":true,"dataset":"items","schema":"a".repeat(64),
        "rows":20,"count":3,"rules":[
            {"name":"price_floor","column":"price","check":{"minimum":0},"broken":bad*3},
            {"name":"needed","column":"code","check":"required","broken":bad},
            {"name":"mapping","column":"city","check":{"depends_on":"zone"},"broken":bad*2}
        ]})
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":snapshot(&head,1),"bases":[snapshot(&base,0)]}),
    )
}
fn check(root: &Path, data: &Value) -> Value {
    results(
        root,
        REPORT,
        data,
        &["measures", "lint", "lint-report", "--rerun"],
    )
}

#[test]
fn report_each_rule_and_separate_completeness_from_consistency() {
    let (root, mut data) = setup();
    let rows = check(&root, &data);
    let rules = &rows[RULES];
    assert_eq!(rules["found"].as_array().map(Vec::len), Some(2), "{rules}");
    assert_eq!(rules["test_runs"]["items / price_floor"]["broken"], 3);
    assert_eq!(rules["test_runs"]["items / price_floor"]["rows"], 20);
    assert_eq!(rules["found"][0]["new"], "yes");
    assert_eq!(
        rows[FILLED]["found"][0]["value"]["number"], 0.95,
        "{}",
        rows[FILLED]
    );
    assert_eq!(rows[G3]["found"][0]["value"]["number"], 0.1, "{}", rows[G3]);
    data["bases"][0]["rules"][0]["broken"] = json!(3);
    let old = check(&root, &data);
    let price = old[RULES]["found"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["item"] == "items / price_floor")
        .unwrap();
    assert_eq!(price["new"], "no");
    let ordinary = results(&root, REPORT, &data, &["fast", "--ci", "--rerun"]);
    for row in [RULES, FILLED, G3] {
        assert!(ordinary.get(row).is_none());
    }
}

#[test]
fn a_missing_group_value_is_not_a_zero_conflict_rate() {
    let (root, mut data) = setup();
    data["head"]["rules"][2]["broken"] = Value::Null;
    let rows = check(&root, &data);
    assert_eq!(rows[G3]["outcome"], "unknown");
    assert_eq!(rows[FILLED]["found"][0]["value"]["number"], 0.95);
    for side in ["/head", "/bases/0"] {
        let s = data.pointer_mut(side).unwrap();
        s["rules"].as_array_mut().unwrap().swap_remove(1);
        s["count"] = json!(2);
    }
    let optional = check(&root, &data);
    assert_eq!(optional[FILLED]["outcome"], "unknown");
    assert_eq!(optional[RULES]["found"].as_array().map(Vec::len), Some(1));
}

#[test]
fn no_clean_answer_for_changed_or_partial_snapshots() {
    let (root, data) = setup();
    for (ptr, bad) in [
        ("/format", json!(2)),
        ("/complete", json!(false)),
        ("/head/complete", json!(false)),
        ("/head/count", json!(2)),
        ("/head/rows", json!(0)),
        ("/head/rules/0/broken", json!(21)),
        ("/head/rules/2/broken", json!(20)),
        ("/head/rules/1/name", json!("price_floor")),
        ("/bases/0/dataset", json!("different")),
        ("/bases/0/rules/0/check/minimum", json!(1)),
        ("/bases/0/schema", json!("b".repeat(64))),
        ("/bases/0/revision", json!("old")),
        ("/bases", json!([])),
    ] {
        let mut broken = data.clone();
        *broken.pointer_mut(ptr).unwrap() = bad;
        let rows = check(&root, &broken);
        for id in [RULES, FILLED, G3] {
            assert_eq!(rows[id]["outcome"], "unknown", "{ptr} {}", rows[id]);
        }
    }
}
