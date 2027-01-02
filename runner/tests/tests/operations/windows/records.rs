use super::{Scratch, Value, configured_for, item, json, results};

const RELEASES: &str = "run.releases.json";
const CHECKS: &str = "run.checks.json";
const LEAD: &str = "lead-time-frequency";
const FAILED: &str = "change-fail-rate";
const RECOVERY: &str = "failed-deploy-recovery";
const WAIT: &str = "ci-wait-time";
const RED: &str = "broken-main-time";

pub(super) fn reports(file: &str, head: Value, base: Value) -> (Scratch, Value) {
    let (root, now, old) = configured_for("operations", file, "");
    let snapshot = |revision: String, observation: Value| json!({"revision":revision,"service":"tasks","complete":true,"window_ms":86_400_000,"observation":observation});
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":snapshot(now,head),"bases":[snapshot(old,base)]}),
    )
}
pub(super) fn read(root: &std::path::Path, file: &str, data: &Value) -> Value {
    results(
        root,
        file,
        data,
        &["measures", "lint", "lint-report", "--rerun"],
    )
}
fn releases() -> (Scratch, Value) {
    let current = json!({
     "changes":[["a",-1_724_400],["b",0]],
     "runs":[["redo",7200,["a","b"],"rework"],["bad",3600,["a"],"live"],["test",15,["b"],"skip"]],
     "incidents":[["first","bad",7200],["last","bad",25200],["provider",null,30000]]
    });
    let old = json!({"changes":[["a",0]],"runs":[["first",3600,["a"],"live"]],"incidents":[]});
    reports(RELEASES, current, old)
}
#[test]
fn first_live_delivery_controls_lead_and_each_failed_deployment_counts_once() {
    let (root, data) = releases();
    let rows = read(&root, RELEASES, &data);
    let lead = item(&rows[LEAD], "median hours / 86400 s");
    assert_eq!(lead["value"]["number"], 241.0);
    assert_eq!(lead["before"][0]["value"]["number"], 1.0);
    assert_eq!(
        item(&rows[LEAD], "P90 hours / 86400 s")["value"]["number"],
        480.0
    );
    assert_eq!(
        item(&rows[LEAD], "per day / 86400 s")["value"]["number"],
        2.0
    );
    let rate = item(&rows[FAILED], "failed / 86400 s");
    assert_eq!(rate["value"]["number"], 0.5);
    assert!(rate["text"].as_str().unwrap().contains("Wilson"));
    assert_eq!(
        item(&rows[FAILED], "rework / 86400 s")["value"]["number"],
        0.5
    );
    let recovery = item(&rows[RECOVERY], "recovery hours / 86400 s");
    assert_eq!(recovery["value"]["number"], 6.0);
    assert!(recovery["before"][0]["value"].is_null());
    assert_eq!(
        rows[RECOVERY]["test_runs"]["tasks"]["failed_deployments"],
        1
    );
}
#[test]
fn an_open_incident_keeps_recovery_unresolved_but_preserves_the_failure_rate() {
    let (root, mut data) = releases();
    data["head"]["observation"]["incidents"][0][2] = Value::Null;
    let rows = read(&root, RELEASES, &data);
    assert_eq!(rows[RECOVERY]["outcome"], "unknown", "{}", rows[RECOVERY]);
    assert_eq!(rows[FAILED]["test_runs"]["tasks"]["unresolved"], 1);
    assert_eq!(
        item(&rows[FAILED], "failed / 86400 s")["value"]["number"],
        0.5
    );
    data["head"]["observation"] = json!({"changes":[],"runs":[],"incidents":[]});
    let empty = read(&root, RELEASES, &data);
    assert_eq!(empty[FAILED]["outcome"], "unknown");
    assert_eq!(
        item(&empty[LEAD], "per day / 86400 s")["value"]["number"],
        0.0
    );
}
#[test]
fn impossible_links_cannot_be_a_successful_deployment_record() {
    let (root, data) = releases();
    for (ptr, bad) in [
        ("/changes/0/1", json!(3800)),
        ("/runs/1/0", json!("redo")),
        ("/runs/0/2", json!(["unknown"])),
        ("/incidents/0/2", json!(20)),
        ("/incidents/1/1", json!("test")),
        ("/incidents/1/0", json!("first")),
    ] {
        let mut d = data.clone();
        *d["head"]["observation"].pointer_mut(ptr).unwrap() = bad;
        let rows = read(&root, RELEASES, &d);
        for k in [LEAD, FAILED, RECOVERY] {
            assert_eq!(rows[k]["outcome"], "unknown", "{ptr} {k}");
        }
    }
}
fn checks() -> (Scratch, Value) {
    let sample = |pushes: Value| json!({"goal_s":600,"initial":"green","pushes":pushes});
    reports(
        CHECKS,
        sample(json!([
            ["a", 0, "main", [["green", 36000], ["red", 3600]]],
            ["b", 20, "branch", [["cancel", 30], ["green", 2420]]],
            ["c", 40, "main", [["optional", 45], ["red", 7200]]],
            ["d", 7205, "main", [["green", 39600]]]
        ])),
        sample(json!([["one", 1, "main", [["green", 601]]]])),
    )
}
#[test]
fn keep_the_first_push_and_discard_obsolete_and_optional_main_results() {
    let (root, data) = checks();
    let rows = read(&root, CHECKS, &data);
    let p = item(&rows[WAIT], "P95 minutes / 86400 s");
    assert_eq!(p["value"]["number"], 600.0);
    assert_eq!(p["before"][0]["value"]["number"], 10.0);
    assert_eq!(p["worse"], "only counted");
    let red = item(&rows[RED], "red share / 86400 s");
    assert_eq!(red["value"]["number"], 10.0 / 24.0);
    assert_eq!(
        item(&rows[RED], "longest hours / 86400 s")["value"]["number"],
        10.0
    );
}
#[test]
fn a_cancelled_run_is_not_a_quick_success_or_a_fixed_main_branch() {
    let (root, mut data) = checks();
    let pushes = &mut data["head"]["observation"]["pushes"];
    pushes[3][3] = json!([["cancel", 7300]]);
    pushes[1][3] = json!([["superseded", 40]]);
    let rows = read(&root, CHECKS, &data);
    assert_eq!(rows[WAIT]["test_runs"]["tasks"]["pending"], 2);
    assert_eq!(rows[RED]["outcome"], "unknown");
    let p = item(&rows[WAIT], "P95 minutes / 86400 s");
    assert_eq!(p["worse"], "only counted", "{p}");
    assert!(p["text"].as_str().unwrap().contains("pending"), "{p}");
}
#[test]
fn incomplete_change_lists_cannot_silently_omit_delivery_delays() {
    let (root, mut data) = releases();
    data["head"]["observation"]["changes"]
        .as_array_mut()
        .unwrap()
        .push(json!(["orphan", 0]));
    assert_eq!(read(&root, RELEASES, &data)[LEAD]["outcome"], "unknown");
}

#[test]
fn simultaneous_results_use_only_the_newest_revision_to_close_an_outage() {
    let (root, mut data) = checks();
    let head = &mut data["head"]["observation"];
    head["initial"] = json!("red");
    head["pushes"] = json!([
        ["b", 2, "main", [["red", 3600]]],
        ["a", 1, "main", [["green", 3600]]],
        ["c", 3, "main", [["green", 7200]]]
    ]);
    let rows = read(&root, CHECKS, &data);
    assert_eq!(
        item(&rows[RED], "longest hours / 86400 s")["value"]["number"],
        2.0
    );
}

#[test]
fn incomplete_previous_pushes_cannot_establish_a_comparison() {
    let (root, mut data) = checks();
    data["bases"][0]["observation"]["pushes"]
        .as_array_mut()
        .unwrap()
        .push(json!(["two", 2, "branch", [["pending", null]]]));
    let rows = read(&root, CHECKS, &data);
    for metric in ["P50 minutes / 86400 s", "P95 minutes / 86400 s"] {
        let earlier = &item(&rows[WAIT], metric)["before"][0];
        assert!(earlier["value"].is_null(), "{earlier}");
    }
}

#[test]
fn reject_tied_outcomes_or_missing_initial_history() {
    let (root, mut data) = checks();
    data["head"]["observation"]["initial"] = Value::Null;
    assert_eq!(read(&root, CHECKS, &data)[RED]["outcome"], "unknown");
    data["head"]["observation"]["initial"] = json!("green");
    data["head"]["observation"]["pushes"][0][3] = json!([["green", 10], ["red", 10]]);
    let rows = read(&root, CHECKS, &data);
    assert_eq!(rows[RED]["outcome"], "unknown");
    assert_eq!(rows[WAIT]["outcome"], "unknown");
}
