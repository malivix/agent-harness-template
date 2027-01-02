use super::{Scratch, Value, configured_for, json, results};
mod counters;
mod estimates;
mod failures;
mod records;

const APDEX: &str = "apdex";
const BURN: &str = "error-budget-burn";
const UP: &str = "availability-mttr";
const LETTERS: &str = "dead-letter-share";
const CACHE: &str = "cache-hit-ratio";
const CANARY: &str = "canary-evidence";
const FRESH: &str = "bounded-staleness";
const ALERTS: &str = "alert-precision-recall";

fn file(row: &str) -> &'static str {
    match row {
        APDEX => "run.responses.json",
        BURN => "run.burn.json",
        UP => "run.incidents.json",
        LETTERS => "run.letters.json",
        CACHE => "run.cache.json",
        CANARY => "run.canary.json",
        FRESH => "run.replicas-pbs.json",
        ALERTS => "run.alerts.json",
        _ => panic!("unsupported row {row}"),
    }
}

fn setup(row: &str) -> (Scratch, Value) {
    let (root, head, base) = configured_for("operations", file(row), "");
    let sample = |revision: String, current: bool| {
        let (window, observation) = match row {
            CANARY => (
                1000,
                json!({"share_ppm":500_000,"requests":[100,100],"prior":[1,1],"constant":true,
                "failures":if current{json!([[1,"new"],[2,"new"],[3,"new"],[4,"new"],[5,"new"],[6,"new"],[7,"new"],[8,"new"],[9,"old"]])}else{json!([])}}),
            ),
            FRESH => (
                1000,
                json!({"replicas":3,"read":1,"write":if current{1}else{2},"versions":2,"goal_ppm":750_000,
                "uniform":true,"repair":false,"time":null}),
            ),
            ALERTS => (
                1000,
                json!({"rule":"slow","tested":true,"events":[[200,500],[10,100]],"alerts":if current{json!([[50,80],[90,110],[500,550]])}else{json!([[30,105],[250,600]])}}),
            ),
            LETTERS => {
                let version = if current { "v2" } else { "v1" };
                (
                    1000,
                    json!({"received":[version,1000],"aside":[version,if current{50}else{1}],"reset":false}),
                )
            }
            CACHE => (
                1000,
                json!({"phase":"warm","hits":[0,1000,if current{0}else{99}],"misses":[0,1000,if current{100}else{1}],"reset":false}),
            ),
            APDEX => (
                1000,
                json!({"target_ms":10,"satisfied":if current{4}else{6},"tolerating":2,"total":10,"errors":1}),
            ),
            BURN => (
                3_600_000,
                json!({"goal_ppm":999_000,"budget_ppm":20000,"period_ms":2_592_000_000_u32,"recent_ms":300_000,
                "all":[if current{200}else{20},10000],"recent":[if current{20}else{2},1000],"reset":false}),
            ),
            UP => (
                36_000_000,
                json!({"goal_ppm":990_000,"requests":[if current{20}else{1},1000],
                "incidents":if current{json!([[10_800_000,18_000_000],[3_600_000,14_400_000],[25_200_000,28_800_000]])}else{json!([])},
                "maintenance":[[7_200_000,10_800_000],[9_000_000,10_800_000]]}),
            ),
            _ => panic!("unsupported row {row}"),
        };
        json!({"revision":revision,"service":"tasks","complete":true,"window_ms":window,"observation":observation})
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":sample(head,true),"bases":[sample(base,false)]}),
    )
}
fn read(root: &std::path::Path, d: &Value, row: &str) -> Value {
    results(
        root,
        file(row),
        d,
        &["measures", "lint", "lint-report", "--rerun"],
    )[row]
        .clone()
}
fn item<'a>(r: &'a Value, name: &str) -> &'a Value {
    r["found"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .find(|f| f["item"] == format!("tasks / {name}"))
        .unwrap_or_else(|| panic!("{name} in {r}"))
}

#[test]
fn response_score_keeps_the_goal_and_all_errors_in_the_denominator() {
    let (root, data) = setup(APDEX);
    let r = read(&root, &data, APDEX);
    let a = item(&r, "T 10 ms / 1000 ms");
    assert_eq!(a["value"]["number"], 0.5);
    assert_eq!(a["before"][0]["value"]["number"], 0.7);
    assert_eq!(a["worse"], "no");
    assert!(a["text"].as_str().unwrap().contains("10 ms"));
    assert_eq!(r["test_runs"]["tasks"]["errors"], 1);
    let mut full = data.clone();
    full["head"]["observation"]["errors"] = json!(4);
    let at_capacity = read(&root, &full, APDEX);
    assert_eq!(
        item(&at_capacity, "T 10 ms / 1000 ms")["value"]["number"],
        0.5
    );
    for (ptr, bad) in [
        ("/head/observation/errors", 5),
        ("/head/observation/total", 0),
        ("/bases/0/observation/target_ms", 5),
        ("/head/observation/target_ms", 0),
        ("/head/window_ms", 999),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = json!(bad);
        assert_eq!(read(&root, &copy, APDEX)["outcome"], "unknown", "{ptr}");
    }
}

#[test]
fn burn_requires_both_windows_strictly_over_the_owner_limit() {
    let (root, mut data) = setup(BURN);
    let r = read(&root, &data, BURN);
    for name in ["long", "short"] {
        let f = item(&r, name);
        assert_eq!(f["value"]["number"], 20.0);
        assert_eq!(f["worse"], "only counted");
        assert!(f["text"].as_str().unwrap().contains("14.4"));
    }
    data["head"]["observation"]["all"] = json!([144, 10000]);
    let tie = read(&root, &data, BURN);
    assert_eq!(item(&tie, "short")["worse"], "no");
    data["head"]["observation"]["all"] = json!([145, 10000]);
    let crossed = read(&root, &data, BURN);
    assert_eq!(item(&crossed, "long")["worse"], "only counted");
    data["head"]["observation"]["recent"] = json!([1, 1000]);
    assert_eq!(item(&read(&root, &data, BURN), "long")["worse"], "no");
}

#[test]
fn owner_burn_limit_still_requires_both_windows() {
    use super::super::{commit, git, write};
    let (root, mut data) = setup(BURN);
    write(
        &root,
        "harness/measures.toml",
        "[error-budget-burn]\nlimit = {kind='fixed',over=15.0}\n",
    );
    let base = commit(&root, "main", None);
    git(&root, &["update-ref", "refs/remotes/origin/main", &base]);
    write(&root, "src/a.txt", "testing paired rates\n");
    data["head"]["revision"] = json!(commit(&root, "feat/a", Some(&base)));
    data["bases"][0]["revision"] = json!(base);
    data["head"]["observation"]["all"] = json!([150, 10000]);
    let at = read(&root, &data, BURN);
    let short = item(&at, "short");
    assert_eq!(short["worse"], "no", "{at}");
    assert!(short["text"].as_str().unwrap().contains("over 15"));
    data["head"]["observation"]["all"] = json!([151, 10000]);
    let above = read(&root, &data, BURN);
    for k in ["long", "short"] {
        assert_eq!(item(&above, k)["worse"], "yes", "{above}");
    }
}

#[test]
fn inconsistent_or_incomplete_traffic_is_not_a_valid_burn_rate() {
    let (root, data) = setup(BURN);
    for (ptr, bad) in [
        ("/head/observation/recent", json!([0, 0])),
        ("/head/observation/recent", json!([201, 500])),
        ("/head/observation/recent", json!([1, 9999])),
        ("/head/observation/reset", json!(true)),
        ("/head/observation/goal_ppm", json!(1_000_000)),
        ("/bases/0/observation/period_ms", json!(86_400_000)),
        ("/bases/0/observation/recent_ms", json!(3_600_000)),
        ("/bases/0/service", json!("other")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy, BURN)["outcome"], "unknown", "{ptr}");
    }
}

#[test]
fn merge_overlapping_incidents_once_and_keep_requests_separate() {
    let (root, mut data) = setup(UP);
    let r = read(&root, &data, UP);
    for (name, number) in [
        ("requests", 0.98),
        ("uptime", 5.0 / 9.0),
        ("downtime hours", 4.0),
        ("MTTF hours", 2.5),
        ("MTTR hours", 2.0),
        ("MTBF hours", 4.5),
    ] {
        assert_eq!(item(&r, name)["value"]["number"], number, "{name}");
    }
    assert_eq!(item(&r, "requests")["worse"], "only counted");
    assert_eq!(item(&r, "downtime hours")["worse"], "no");
    assert!(item(&r, "MTTR hours")["before"][0]["value"].is_null());
    data["head"]["observation"]["incidents"][2][1] = Value::Null;
    let active = read(&root, &data, UP);
    assert_eq!(item(&active, "downtime hours")["value"]["number"], 6.0);
    assert_eq!(active["test_runs"]["tasks"]["open"], 1);
    assert!(
        !active["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["item"] == "tasks / MTTR hours")
    );
    assert!(active["open"][0]["why"].is_string());
}

#[test]
fn maintenance_is_excluded_and_time_cannot_substitute_for_traffic() {
    let (root, mut data) = setup(UP);
    data["head"]["observation"]["incidents"] = json!([[7_200_000, 10_800_000]]);
    data["head"]["observation"]["requests"] = Value::Null;
    let r = read(&root, &data, UP);
    assert_eq!(item(&r, "uptime")["value"]["number"], 1.0);
    assert_eq!(r["test_runs"]["tasks"]["failures"], 0);
    assert!(r["open"][0]["why"].is_string());
    for bad in [
        json!([[0, 36_000_000]]),
        json!([[5, 2]]),
        json!([[0, 36_000_001]]),
    ] {
        data["head"]["observation"]["maintenance"] = bad;
        assert_eq!(read(&root, &data, UP)["outcome"], "unknown");
    }
}
