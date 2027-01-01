use super::*;
use serde_json::{Value, json};

fn report() -> Value {
    let sample = |size: u64, reads: u64| {
        let run = json!({"Planning Time":400.0,"Execution Time":0.5,
            "Plan":{"Node Type":"Index Scan","Plan Rows":1,"Actual Rows":1,"Actual Loops":1,
            "Shared Hit Blocks":2,"Shared Read Blocks":reads,"Filter":"private-expression"}});
        json!({"size":size,"analyzed":true,"warm":true,"runs":[run,run]})
    };
    let snapshot = |revision: &str, reads: u64| {
        json!({"revision":revision,"complete":true,
        "conditions":"lab","seed":1,"count":1,"entries":[{"name":"lookup","path":"orders.sql",
        "line":3,"background":false,"aggregate":false,"production_size":100,
        "samples":[sample(10,1),sample(100,reads)]}]})
    };
    json!({"format":1,"complete":true,"producer":"postgresql","version":"16",
        "head":snapshot("new",10),"bases":[snapshot("old",1)]})
}

fn run(row: &str, data: &Value) -> Result<Vec<EvidenceFact>, Reason> {
    read(
        row,
        &data.to_string(),
        "report:lab.pg-plans.json",
        "new",
        &["old".into()],
    )
}

#[test]
fn the_estimate_is_per_loop_and_unexecuted_nodes_are_absent() {
    let mut data = report();
    let plan = &mut data["head"]["entries"][0]["samples"][1]["runs"][1]["Plan"];
    plan["Plans"] = json!([
        {"Node Type":"Index Scan","Plan Rows":1,"Actual Rows":5000,"Actual Loops":4},
        {"Node Type":"Seq Scan","Plan Rows":50,"Actual Rows":2,"Actual Loops":3},
        {"Node Type":"Seq Scan","Plan Rows":50,"Actual Rows":0,"Actual Loops":3},
        {"Node Type":"Seq Scan","Plan Rows":50,"Actual Rows":0,"Actual Loops":0}]);
    let facts = run("planner-q-error", &data).unwrap();
    assert_eq!(
        facts.iter().map(|f| f.value).collect::<Vec<_>>(),
        [1.0, 5000.0, 25.0]
    );
    assert!(facts[1].text.as_ref().unwrap().contains("4 loops"));
    assert!(
        !serde_json::to_string(&facts)
            .unwrap()
            .contains("private-expression")
    );
}

#[test]
fn a_trend_needs_twenty_prior_errors_for_the_same_node() {
    let mut data = report();
    let check = |d: &Value| run("planner-q-error", d).unwrap()[0].text.clone().unwrap();
    data["head"]["entries"][0]["prior_errors"] = json!([vec![2; 19]]);
    assert!(!check(&data).contains("mean"));
    data["head"]["entries"][0]["prior_errors"] = json!([vec![2; 20]]);
    assert!(check(&data).contains("mean 2.00, change -1.00"));
}

#[test]
fn timing_needs_a_warm_second_execution_at_the_declared_scale() {
    let mut data = report();
    let get = |d: &Value| run("query-time", d);
    data["head"]["entries"][0]["samples"][1]["runs"][0]["Execution Time"] = json!(600);
    assert_eq!(get(&data).unwrap()[0].value, 0.5);
    for path in [
        "/head/entries/0/samples/1/analyzed",
        "/head/entries/0/samples/1/warm",
        "/head/entries/0/samples/1/runs/1/Execution Time",
        "/head/entries/0/production_size",
        "/complete",
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(path).unwrap() = json!(false);
        assert!(get(&bad).is_err(), "{path}");
    }
    data["head"]["entries"][0]["production_size"] = json!(101);
    assert_eq!(get(&data).unwrap()[0].unit.as_deref(), Some("unresolved"));
}

#[test]
fn growth_uses_root_hits_and_reads_even_with_no_returned_rows() {
    let mut data = report();
    let get = |d: &Value| run("pages-per-row", d);
    for run in data["head"]["entries"][0]["samples"][1]["runs"]
        .as_array_mut()
        .unwrap()
    {
        run["Plan"]["Actual Rows"] = json!(0);
        run["Plan"]["Shared Hit Blocks"] = json!(3);
    }
    let facts = get(&data).unwrap();
    assert_eq!(facts[0].value, 10.0);
    assert_eq!(facts[0].base, Some(0.0));
    data["bases"][0]["entries"][0]["samples"][0]["size"] = json!(20);
    assert_eq!(get(&data).unwrap_err(), Reason::UnclearLink);
}

#[test]
fn equivalent_growth_does_not_depend_on_the_initial_block_count() {
    let mut data = report();
    for (path, start) in [("/head", 4), ("/bases/0", 1)] {
        let samples = data.pointer_mut(path).unwrap()["entries"][0]["samples"]
            .as_array_mut()
            .unwrap();
        for (sample, hits) in samples.iter_mut().zip([start, start + 1]) {
            for run in sample["runs"].as_array_mut().unwrap() {
                run["Plan"]["Actual Rows"] = json!(3);
                run["Plan"]["Shared Hit Blocks"] = json!(hits);
                run["Plan"]["Shared Read Blocks"] = json!(0);
            }
        }
    }
    let measure = |d: &Value| run("pages-per-row", d).unwrap().pop().unwrap();
    let tie = measure(&data);
    assert_eq!(Some(tie.value), tie.base);
    data["head"]["entries"][0]["samples"][1]["runs"][1]["Plan"]["Shared Hit Blocks"] = json!(6);
    assert!(measure(&data).value > tie.value);
}

#[test]
fn an_empty_new_lookup_cannot_hide_a_measured_fault() {
    let mut data = report();
    let mut extra = data["head"]["entries"][0].clone();
    extra["name"] = json!("extra");
    for run in extra["samples"][1]["runs"].as_array_mut().unwrap() {
        run["Plan"]["Actual Rows"] = json!(0);
    }
    data["head"]["count"] = json!(2);
    data["head"]["entries"].as_array_mut().unwrap().push(extra);
    data["head"]["entries"][0]["samples"][1]["runs"][1]["Plan"]["Plan Rows"] = json!(5000);
    for (row, wanted) in [("planner-q-error", 5000.0), ("pages-per-row", 9.0)] {
        let facts = run(row, &data).unwrap();
        assert!(facts.iter().any(|f| f.value.total_cmp(&wanted).is_eq()));
        assert!(
            facts
                .iter()
                .any(|f| f.name.as_deref() == Some("extra")
                    && f.unit.as_deref() == Some("unresolved"))
        );
    }
}

#[test]
fn a_declared_aggregate_needs_an_aggregate_plan_on_both_sides() {
    let mut data = report();
    data["head"]["entries"][0]["aggregate"] = json!(true);
    assert_eq!(
        run("pages-per-row", &data).unwrap_err(),
        Reason::UnclearLink
    );
    data["bases"][0]["entries"][0]["aggregate"] = json!(true);
    for key in ["/bases/0", "/head"] {
        for sample in data.pointer_mut(key).unwrap()["entries"][0]["samples"]
            .as_array_mut()
            .unwrap()
        {
            for run in sample["runs"].as_array_mut().unwrap() {
                run["Plan"]["Node Type"] = json!("Aggregate");
            }
        }
    }
    let facts = run("pages-per-row", &data).unwrap();
    assert!(
        serde_json::from_str::<PageGrowth>(facts[0].text.as_ref().unwrap())
            .unwrap()
            .aggregate
    );
}
