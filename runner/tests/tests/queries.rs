use super::{GATES, commit, git, profile_of, project, write};
use serde_json::{Value, json};

#[test]
fn a_migration_can_break_one_query_while_another_remains_unread() {
    let root = project();
    let gates = GATES
        .replace("tool_reports", "database_rig")
        .replace("lint.sarif", "run.prepared.json");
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
    let snapshot = |revision: &str, first: &str, second: &str| {
        json!({
            "revision":revision,"complete":true,"migrated":true,"count":2,"queries":[
            {"name":"quantity","line":1,"path":"orders.sql","result":first},
            {"name":"other","line":2,"path":"orders.sql","result":second}]
        })
    };
    let mut report = json!({"format":1,"complete":true,"producer":"sqlite","version":"3.46.1",
        "head":snapshot(&head,"invalid","unknown"),"bases":[snapshot(&base,"fits","fits")]});
    let run = |data: &Value| {
        write(&root, "in/run.prepared.json", &data.to_string());
        let (file, log) = profile_of(&root, &["fast", "--ci", "--rerun"]);
        let profile: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        profile["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["row"] == "queries-off-schema")
            .expect(&log)
            .clone()
    };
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
