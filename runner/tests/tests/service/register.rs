use super::{configured, json, results};

const INPUT: &str = "run.register.json";
const ROW: &str = "linearizability";
const ARGS: &[&str] = &["measures", "lint", "lint-report", "--rerun"];

#[test]
fn an_overlapping_read_can_see_the_old_value_until_the_write_returns() {
    let (root, head, _base) = configured(INPUT, "");
    let mut report = json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":{"revision":head,"ready":true,"complete":true,"count":3,"initial":0,
        "events":[[1,2,"first","write",1],[3,4,"first","read",0],[5,6,"second","read",0]]},"bases":[]});
    let read = |data: &serde_json::Value| results(&root, INPUT, data, ARGS)[ROW].clone();
    let violation = read(&report);
    assert_eq!(violation["found"][0]["item"], "first", "{violation}");
    assert_eq!(violation["found"].as_array().map(Vec::len), Some(1));
    report["head"]["events"][0][1] = json!(7);
    let valid = read(&report);
    assert_eq!(valid["outcome"], "clear", "{valid}");
    report["head"]["events"][2][1] = json!(4);
    assert_eq!(read(&report)["outcome"], "unknown");
    report["head"]["events"][2][1] = json!(6);
    report["head"]["complete"] = json!(false);
    assert_eq!(read(&report)["outcome"], "unknown");
}

#[test]
fn concurrent_reads_cannot_observe_a_single_write_in_reverse_order() {
    let (root, head, _base) = configured(INPUT, "");
    let data = json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":{"revision":head,"ready":true,"complete":true,"count":3,"initial":0,
        "events":[[2,3,"counter","read",1],[4,5,"counter","read",0],[1,6,"counter","write",1]]},"bases":[]});
    let rows = results(&root, INPUT, &data, ARGS);
    assert_eq!(rows[ROW]["found"][0]["item"], "counter", "{}", rows[ROW]);
}

#[test]
fn report_each_key_that_could_not_be_checked() {
    let (root, head, _base) = configured(INPUT, "");
    let mut events = vec![json!([1, 2, "small", "read", 1])];
    for key in ["large", "bigger"] {
        for _ in 0..65 {
            let start = events.len() * 2 + 1;
            events.push(json!([start, start + 1, key, "read", 0]));
        }
    }
    let report = json!({"format":1,"producer":"example","version":"1","complete":true,
        "head":{"revision":head,"ready":true,"complete":true,"count":events.len(),"initial":0,
        "events":events},"bases":[]});
    let row = &results(&root, INPUT, &report, ARGS)[ROW];
    assert_eq!(row["found"][0]["item"], "small", "{row}");
    for key in ["large", "bigger"] {
        assert_eq!(row["test_runs"][key]["operations"], 65, "{row}");
        assert_eq!(row["test_runs"][key]["too_many_operations"], 1);
    }
}
