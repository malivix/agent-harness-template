use super::{GATES, commit, git, profile_of, project, write};
use serde_json::{Value, json};

mod recovery;

fn configured(input: &str) -> (super::Scratch, String, String) {
    let root = project();
    let gates = GATES
        .replace("tool_reports", "database_rig")
        .replace("lint.sarif", input);
    write(&root, "harness/gates.toml", &gates);
    write(
        &root,
        "orders.sql",
        "SELECT qty FROM orders;\nSELECT code FROM orders;\n",
    );
    let base = git(&root, &["rev-parse", "main"]);
    let head = commit(&root, "feat/a", Some(&base));
    git(&root, &["update-ref", "refs/remotes/origin/main", &base]);
    git(
        &root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    (root, head, base)
}

fn read_row(root: &std::path::Path, input: &str, row: &str, data: &Value) -> Value {
    profile_row(root, input, row, data, &["fast", "--ci", "--rerun"])
}

fn profile_row(
    root: &std::path::Path,
    input: &str,
    row: &str,
    data: &Value,
    args: &[&str],
) -> Value {
    write(root, &format!("in/{input}"), &data.to_string());
    let (file, log) = profile_of(root, args);
    let profile: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    profile["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["row"] == row)
        .expect(&log)
        .clone()
}

#[test]
fn a_migration_can_break_one_query_while_another_remains_unread() {
    let (root, head, base) = configured("run.prepared.json");
    let snapshot = |revision: &str, first: &str, second: &str| {
        json!({
            "revision":revision,"complete":true,"migrated":true,"count":2,"queries":[
            {"name":"quantity","line":1,"path":"orders.sql","result":first},
            {"name":"other","line":2,"path":"orders.sql","result":second}]
        })
    };
    let mut report = json!({"format":1,"complete":true,"producer":"sqlite","version":"3.46.1",
        "head":snapshot(&head,"invalid","unknown"),"bases":[snapshot(&base,"fits","fits")]});
    let run = |data: &Value| read_row(&root, "run.prepared.json", "queries-off-schema", data);
    let row = run(&report);
    assert_eq!(row["found"][0]["item"], "quantity", "{row}");
    assert_eq!(row["found"][0]["new"], "yes", "{row}");
    assert_eq!(row["test_runs"]["queries"]["readable"], 1);
    assert_eq!(row["test_runs"]["queries"]["total"], 2);
    assert_eq!(row["open"][0]["lines"], json!([2, 2]), "{row}");
    report["head"] = snapshot(&head, "wrong_type", "fits");
    report["bases"][0] = snapshot(&base, "wrong_type", "fits");
    let inherited = run(&report);
    assert_eq!(inherited["found"][0]["new"], "no", "{inherited}");
    report["bases"][0] = snapshot(&base, "unknown", "fits");
    let unresolved = run(&report);
    assert_eq!(unresolved["found"][0]["new"], "not known", "{unresolved}");
    report["head"] = snapshot(&head, "fits", "fits");
    assert_eq!(run(&report)["outcome"], "clear");
    report["head"]["migrated"] = json!(false);
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn a_surviving_query_edit_is_a_gap_only_if_no_test_caught_an_edit() {
    let file = "run.query-edits.json";
    let (root, head, base) = configured(file);
    let run = |data: &Value| read_row(&root, file, "query-config-mutants", data);
    let mut report = json!({"format":1,"producer":"sqlite","version":"3.55","complete":true,
        "head":{"revision":head,"complete":true,"count":1,"queries":[{
            "name":"lookup","path":"orders.sql","line":2,"identity":"a".repeat(64),"count":1,
            "edits":[{"operator":"join","site":12,"outcome":"survived","reached":1,"rerun":1}]
        }]},
        "bases":[{"revision":base,"complete":true,"count":0,"queries":[]}]});
    let first = run(&report);
    assert_eq!(first["found"][0]["item"], "lookup", "{first}");
    assert_eq!(first["test_runs"]["lookup"]["survived"], 1);
    let query = &mut report["head"]["queries"][0];
    query["count"] = json!(2);
    query["edits"]
        .as_array_mut()
        .unwrap()
        .push(json!({"operator":"limit","site":57,"outcome":"caught","reached":1,"rerun":1}));
    let detected = run(&report);
    assert_eq!(detected["outcome"], "clear", "{detected}");
    assert_eq!(detected["test_runs"]["lookup"]["caught"], 1);
    report["head"]["queries"][0]["edits"][1]["rerun"] = json!(0);
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn paired_driver_counts_reach_the_profile_and_a_full_page_does_not() {
    let file = "run.item-calls.json";
    let (root, head, base) = configured(file);
    let run = |data: &Value| read_row(&root, file, "calls-per-item", data);
    let snapshot = |revision: &str, calls: u32| {
        json!({
            "revision":revision,"complete":true,"count":1,"seed":17,"entries":[
            {"name":"orders","path":"src/a.txt","line":1,"channel":"sql","page_limit":10,"batch":true,
            "runs":[{"size":2,"returned":2,"calls":3,"complete":true},{"size":6,"returned":6,"calls":calls,"complete":true}]}]
        })
    };
    let mut report = json!({"format":1,"producer":"sqlite","version":"3.55","complete":true,
        "head":snapshot(&head,7),"bases":[snapshot(&base,3)]});
    let row = run(&report);
    assert_eq!(row["found"][0]["value"]["number"], 1.0, "{row}");
    assert_eq!(
        row["found"][0]["before"][0]["value"]["number"], 0.0,
        "{row}"
    );
    assert_eq!(row["test_runs"]["orders"]["extra_calls"], 4, "{row}");
    report["head"]["entries"][0]["page_limit"] = json!(6);
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn list_appends_expose_write_skew_only_when_the_level_forbids_it() {
    let input = "run.isolation.json";
    let (root, head, base) = configured(input);
    let history = |revision: &str, seen: Vec<u32>| {
        json!({
        "revision":revision,"complete":true,"count":2,"seed":5,"level":"serializable","name":"stock","path":"orders.sql","line":2,
        "transactions":[{"id":1,"reads":[["b",[]]],"appends":["a"]},{"id":2,"reads":[["a",seen]],"appends":["b"]}],
        "lists":[["a",[1]],["b",[2]]]})
    };
    let mut report = json!({"format":1,"producer":"driver","version":"16.10","complete":true,
        "head":history(&head,vec![]),"bases":[history(&base,vec![1])]});
    let read = |data: &Value| {
        profile_row(
            &root,
            input,
            "isolation-anomalies",
            data,
            &["measures", "lint", "lint-report", "--rerun"],
        )
    };
    let row = read(&report);
    assert_eq!(row["found"][0]["new"], "yes", "{row}");
    assert!(row["found"][0]["text"].as_str().unwrap().contains("G2"));
    let mut both = report.clone();
    for pos in ["/head", "/bases/0"] {
        let snap = both.pointer_mut(pos).unwrap();
        snap["count"] = json!(4);
        for id in [3, 4] {
            snap["transactions"]
                .as_array_mut()
                .unwrap()
                .push(json!({"id":id,"reads":[],"appends":["c","d"]}));
        }
        snap["lists"]
            .as_array_mut()
            .unwrap()
            .extend([json!(["c", [3, 4]]), json!(["d", [4, 3]])]);
    }
    let multiple = read(&both);
    let findings = multiple["found"].as_array().unwrap();
    assert_eq!(findings.len(), 2, "{multiple}");
    for (name, new) in [("stock G0", "no"), ("stock G2", "yes")] {
        assert!(
            findings
                .iter()
                .any(|f| f["item"] == name && f["new"] == new),
            "{multiple}"
        );
    }
    report["bases"][0] = history(&base, vec![]);
    assert_eq!(read(&report)["found"][0]["new"], "no");
    report["head"]["level"] = json!("read_committed");
    assert_eq!(read(&report)["outcome"], "unknown");
    report["bases"][0]["level"] = json!("read_committed");
    let weak = read(&report);
    assert_eq!(weak["outcome"], "clear", "{weak}");
    report["head"]["lists"][1][1] = json!([]);
    assert_eq!(read(&report)["outcome"], "unknown");
}

#[test]
fn opposite_lock_orders_are_separate_from_observed_deadlocks() {
    let file = "run.lock-order.json";
    let (root, head, _base) = configured(file);
    let run = |d: &Value| read_row(&root, file, "db-lock-order-cycles", d);
    let tx = |id: u32, keys: &[&str]| {
        json!({"id":id,"operation":"reserve","path":"orders.sql","line":id,
        "locks":keys,"outcome":"committed"})
    };
    let mut report = json!({"format":1,"producer":"driver","version":"1","revision":head,"complete":true,
        "store":"stock","granularity":"row","count":2,"transactions":[tx(1,&["a","b"]),tx(2,&["b","a"])],
        "production":{"transactions":400,"deadlocks":1}});
    let row = run(&report);
    assert_eq!(row["found"].as_array().map(Vec::len), Some(1), "{row}");
    assert_eq!(row["test_runs"]["stock"]["cycles"], 1, "{row}");
    assert_eq!(row["test_runs"]["stock"]["deadlocks"], 0);
    assert_eq!(
        row["test_runs"]["stock"]["production_deadlocks_per_million"],
        2500
    );
    report["transactions"][1] = tx(2, &["a", "b", "a"]);
    assert_eq!(run(&report)["outcome"], "clear");
    report["transactions"][0]["outcome"] = json!("deadlock");
    let missing = run(&report);
    assert_eq!(missing["test_runs"]["stock"]["unretried"], 1, "{missing}");
    assert!(
        missing["found"][0]["text"]
            .as_str()
            .unwrap()
            .contains("retry")
    );
    report["transactions"][1]["retry_of"] = json!(1);
    let retried = run(&report);
    assert_eq!(retried["outcome"], "clear", "{retried}");
    assert_eq!(retried["test_runs"]["stock"]["deadlocks"], 1);
    report["production"]["transactions"] = json!(0);
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn a_rule_needs_a_matching_query_and_a_successful_parallel_control() {
    let file = "run.parallel.json";
    let (root, _, base) = configured(file);
    write(
        &root,
        "harness/declared.toml",
        "[[rule]]\nstore='stock'\nname='remaining'\nquery='SELECT qty FROM stock WHERE qty < 0'\n",
    );
    write(&root, "reserve.py", "def reserve(): pass\n");
    let head = commit(&root, "feat/a", Some(&base));
    let snapshot = |revision: &str, bad: u32| {
        json!({"revision":revision,"complete":true,"count":1,"seed":7,"workers":2,"rounds":2,
        "entries":[{"store":"stock","name":"remaining","operation":"reserve","query_hash":"1ba36939b8c0abaa46c00da12aab3d7f4ee22f7b496a3bf6afa8467b608466f1",
        "path":"reserve.py","line":1,"control":[[2,1],[2,1]],"actual":[[2,bad],[2,0]]}]})
    };
    let mut report = json!({"format":1,"producer":"sqlite","version":"3.46","complete":true,
        "head":snapshot(&head,1),"bases":[snapshot(&base,0)]});
    let run = |d: &Value| read_row(&root, file, "business-rule-under-parallel", d);
    let row = run(&report);
    assert_eq!(row["found"][0]["new"], "yes", "{row}");
    assert_eq!(
        row["test_runs"]["stock / remaining"]["violations"], 1,
        "{row}"
    );
    report["bases"][0] = snapshot(&base, 1);
    assert_eq!(run(&report)["found"][0]["new"], "no");
    report["head"] = snapshot(&head, 0);
    assert_eq!(run(&report)["outcome"], "clear");
    report["head"]["entries"][0]["control"] = json!([[2, 0], [2, 0]]);
    assert_eq!(run(&report)["outcome"], "unknown");
    report["head"] = snapshot(&head, 0);
    report["head"]["entries"][0]["query_hash"] = json!("a".repeat(64));
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn the_same_lookup_can_start_scanning_the_table() {
    let file = "run.pg-plans.json";
    let (root, head, base) = configured(file);
    let run = |data: &Value| read_row(&root, file, "pages-per-row", data);
    let sample = |size: u32, hits: u32| {
        let plan = json!({"Plan":{"Node Type":if hits>4 {"Seq Scan"} else {"Index Scan"},
            "Plan Rows":1,"Actual Rows":1,"Actual Loops":1,"Shared Hit Blocks":hits,"Shared Read Blocks":1},
            "Planning Time":90.0,"Execution Time":0.1});
        json!({"size":size,"analyzed":true,"warm":true,"runs":[plan,plan]})
    };
    let snapshot = |revision: &str, hits: u32| {
        json!({"revision":revision,"complete":true,
        "conditions":"local_v1","seed":1,"count":1,"entries":[{"name":"orders","path":"orders.sql",
        "line":1,"background":false,"aggregate":false,"production_size":20000,
        "samples":[sample(2000,3),sample(20000,hits)]}]})
    };
    let mut report = json!({"format":1,"complete":true,"producer":"postgresql","version":"16.10",
        "head":snapshot(&head,243),"bases":[snapshot(&base,3)]});
    let row = run(&report);
    assert_eq!(row["found"][0]["value"]["number"], 240.0, "{row}");
    assert_eq!(
        row["found"][0]["before"][0]["value"]["number"], 0.0,
        "{row}"
    );
    let mut extra = report["head"]["entries"][0].clone();
    extra["name"] = json!("another");
    report["head"]["count"] = json!(2);
    report["head"]["entries"]
        .as_array_mut()
        .unwrap()
        .push(extra);
    let mixed = run(&report);
    assert_eq!(mixed["found"][0]["value"]["number"], 240.0, "{mixed}");
    assert_eq!(mixed["open"][0]["lines"], json!([1, 1]), "{mixed}");
    report["head"]["conditions"] = json!("cold");
    assert_eq!(run(&report)["outcome"], "unknown");
}

#[test]
fn only_a_previously_working_query_can_demonstrate_a_broken_upgrade() {
    let file = "run.compatibility.json";
    let (root, head, base) = configured(file);
    let run = |data: &Value| read_row(&root, file, "old-release-new-schema", data);
    let mut report = json!({"format":1,"complete":true,"producer":"sqlite","version":"3.46.1",
        "head":head,"trials":[{"revision":base,"complete":true,"migrated":true,
        "seeded_rows":10,"migrated_rows":10,"count":1,"queries":[
        {"name":"old_quantity","path":"orders.sql","line":1,"before":"fits","after":"invalid"}]}]});
    let broken = run(&report);
    assert_eq!(broken["found"][0]["new"], "yes", "{broken}");
    assert_eq!(broken["test_runs"]["compatibility"]["broken"], 1);
    report["trials"][0]["queries"][0]["after"] = json!("wrong_arity");
    let mismatch = run(&report);
    assert_eq!(
        mismatch["found"][0]["text"], "the old insert supplies the wrong number of values",
        "{mismatch}"
    );
    report["trials"][0]["queries"][0]["after"] = json!("invalid");
    report["trials"][0]["queries"][0]["before"] = json!("invalid");
    assert_eq!(run(&report)["outcome"], "unknown");
    report["trials"][0]["queries"][0]["before"] = json!("fits");
    report["trials"][0]["queries"][0]["after"] = json!("fits");
    assert_eq!(run(&report)["outcome"], "clear");
    report["trials"][0]["seeded_rows"] = json!(0);
    assert_eq!(run(&report)["outcome"], "unknown");
}
