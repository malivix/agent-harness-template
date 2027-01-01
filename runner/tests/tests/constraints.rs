use super::Scratch;
use super::{GATES, commit, git, profile_of, project, write};
use serde_json::{Value, json};
use std::path::Path;

fn orders() -> Scratch {
    let root = project();
    let gates = GATES
        .replace("tool_reports", "database_rig")
        .replace("lint.sarif", "run.constraints.json");
    write(&root, "harness/gates.toml", &gates);
    write(
        &root,
        "orders.sql",
        "CREATE TABLE orders (id CONSTRAINT id CHECK(id > 0), qty CONSTRAINT qty CHECK(qty >= 0));\n",
    );
    root
}

fn target(root: &Path, main: &str) {
    git(root, &["update-ref", "refs/remotes/origin/main", main]);
    git(
        root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
}

fn report(revision: &str, main: &str) -> Value {
    json!({
        "format":1, "producer":"sqlite","version":"3.46.1","path":"orders.sql",
        "head":{"revision":revision,"complete":true,"count":2,"rules":["id","qty"]},
        "bases":[{"revision":main,"complete":true,"count":1,"rules":["id"]}],
        "complete":true,"tests":[{"rule":"qty","line":1,"valid":"accepted",
            "invalid":"accepted","rolled_back":[true,true]}]
    })
}

fn check(root: &Path, report: &Value) -> Value {
    write(root, "in/run.constraints.json", &report.to_string());
    let (path, text) = profile_of(root, &["fast", "--ci", "--rerun"]);
    let bytes = std::fs::read(path).unwrap();
    let profile: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let rows = profile["rows"].as_array().unwrap();
    rows.iter()
        .find(|r| r["row"] == "constraint-coverage")
        .expect(&text)
        .clone()
}

#[test]
fn a_constraint_needs_a_matching_revision_and_the_right_rejection() {
    let root = orders();
    let main = git(&root, &["rev-parse", "main"]);
    let revision = commit(&root, "feat/a", Some(&main));
    target(&root, &main);
    let mut data = report(&revision, &main);
    let row = check(&root, &data);
    assert_eq!(row["found"][0]["item"], "qty", "{row}");
    assert_eq!(row["found"][0]["new"], "yes", "{row}");
    assert_eq!(row["test_runs"]["constraints"]["covered"], 0);
    assert_eq!(row["test_runs"]["constraints"]["new"], 1);
    data["tests"][0]["invalid"] = json!({"refused":"id"});
    let inconclusive = check(&root, &data);
    assert_eq!(inconclusive["outcome"], "unknown");
    assert_eq!(
        inconclusive["open"][0]["why"], "the examples did not isolate the constraint",
        "{inconclusive}"
    );
    assert_eq!(inconclusive["test_runs"]["constraints"]["unresolved"], 1);
    data["tests"][0]["invalid"] = json!({"refused":"qty"});
    let covered = check(&root, &data);
    assert_eq!(covered["outcome"], "clear");
    assert_eq!(covered["test_runs"]["constraints"]["covered"], 1);
    data["head"]["revision"] = json!(main);
    assert_eq!(check(&root, &data)["outcome"], "unknown");
}

#[test]
fn a_constraint_needs_every_merge_base() {
    let root = orders();
    let left = git(&root, &["rev-parse", "HEAD"]);
    let base = git(&root, &["rev-parse", "main"]);
    let old_tree = git(&root, &["rev-parse", "main^{tree}"]);
    let right = git(
        &root,
        &["commit-tree", &old_tree, "-p", &base, "-m", "other"],
    );
    let main = git(
        &root,
        &[
            "commit-tree",
            &old_tree,
            "-p",
            &right,
            "-p",
            &left,
            "-m",
            "main",
        ],
    );
    git(&root, &["update-ref", "refs/heads/main", &main]);
    git(&root, &["add", "-A"]);
    let tree = git(&root, &["write-tree"]);
    let revision = git(
        &root,
        &[
            "commit-tree",
            &tree,
            "-p",
            &left,
            "-p",
            &right,
            "-m",
            "merge",
        ],
    );
    git(&root, &["update-ref", "refs/heads/feat/a", &revision]);
    assert_eq!(
        git(&root, &["merge-base", "--all", "HEAD", "main"])
            .lines()
            .count(),
        2
    );
    target(&root, &main);
    let mut data = report(&revision, &right);
    data["bases"].as_array_mut().unwrap().push(json!({
        "revision":left,"complete":true,"count":0,"rules":[]
    }));
    let row = check(&root, &data);
    assert_eq!(row["found"][0]["new"], "yes", "{row}");
    data["bases"].as_array_mut().unwrap().pop();
    assert_eq!(check(&root, &data)["outcome"], "unknown");
}
