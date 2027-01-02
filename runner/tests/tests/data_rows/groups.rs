use super::{Scratch, Value, configured_for, json, results};

const PRIVACY: &str = "k-anonymity";
const SLICES: &str = "worst-slice-gap";

fn setup(row: &str) -> (Scratch, Value) {
    let (root, head, base) = configured_for("data_rows", file(row), "");
    let snapshot = |revision: &str, current: bool| {
        if row == PRIVACY {
            json!({"revision":revision,"complete":true,"dataset":"items",
            "keys":["area","year"],"category":"kind","minimum_k":2,
            "minimum_l":2,"maximum_t_nano":500_000_000,"groups":2,"rows":4,
            "k":if current{1}else{2},"l":if current{1}else{2},
            "t":if current{[3,4]}else{[0,1]}})
        } else {
            json!({"revision":revision,"complete":true,"dataset":"items","metric":"recall",
        "partition":"region","outcome":"hit","minimum":5,"count":2,"groups":[
            {"name":"east","counts":[if current{60}else{90},100]},
            {"name":"west","counts":[90,100]}]})
        }
    };
    (
        root,
        json!({"format":1,"producer":"example","version":"1","complete":true,
       "head":snapshot(&head,true),"bases":[snapshot(&base,false)]}),
    )
}
fn file(row: &str) -> &'static str {
    if row == PRIVACY {
        "run.privacy.json"
    } else {
        "run.slices.json"
    }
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
        .unwrap()
        .iter()
        .find(|f| f["item"] == name)
        .unwrap()
}

#[test]
fn report_each_of_the_three_anonymity_limits_separately() {
    let (root, mut data) = setup(PRIVACY);
    let r = read(&root, &data, PRIVACY);
    assert_eq!(r["found"].as_array().map(Vec::len), Some(3), "{r}");
    for (name, number) in [("items / k", 1.0), ("items / l", 1.0), ("items / t", 0.75)] {
        let f = item(&r, name);
        assert_eq!(f["value"]["number"], number);
        assert_eq!(f["worse"], "only counted");
    }
    data["head"]["t"] = json!([1, 2]);
    data["head"]["k"] = json!(2);
    let boundary = read(&root, &data, PRIVACY);
    assert_eq!(item(&boundary, "items / t")["worse"], "no");
    assert_eq!(item(&boundary, "items / k")["worse"], "no");
    assert_eq!(item(&boundary, "items / l")["worse"], "only counted");
}

#[test]
fn reject_inconsistent_groups_or_a_changed_owner_policy() {
    let (root, data) = setup(PRIVACY);
    for (ptr, bad) in [
        ("/head/keys", json!([])),
        ("/head/keys", json!(["area", "area"])),
        ("/head/category", json!("year")),
        ("/head/groups", json!(1)),
        ("/head/k", json!(3)),
        ("/head/l", json!(2)),
        ("/head/t", json!([1, 0])),
        ("/head/t", json!([4, 5])),
        ("/head/maximum_t_nano", json!(1_000_000_001)),
        ("/bases/0/minimum_k", json!(3)),
        ("/bases/0/keys/0", json!("location")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy, PRIVACY)["outcome"], "unknown", "{ptr}");
    }
}

#[test]
fn use_each_groups_own_interval_and_denominator() {
    let (root, mut data) = setup(SLICES);
    data["bases"][0]["groups"].as_array_mut().unwrap().reverse();
    let r = read(&root, &data, SLICES);
    assert_eq!(r["found"].as_array().map(Vec::len), Some(3), "{r}");
    let east = item(&r, "items / recall / east");
    assert_eq!(east["value"]["number"], 0.6);
    assert_eq!(east["before"][0]["value"]["number"], 0.9);
    assert_eq!(east["worse"], "only counted");
    assert!(east["text"].as_str().unwrap().contains("95%"));
    assert_eq!(
        item(&r, "items / recall / largest gap")["value"]["number"],
        0.3
    );
    data["head"]["groups"][0]["counts"] = json!([5, 8]);
    data["bases"][0]["groups"][1]["counts"] = json!([7, 8]);
    let small = read(&root, &data, SLICES);
    assert_eq!(item(&small, "items / recall / east")["worse"], "no");
    assert_eq!(item(&small, "items / recall / largest gap")["worse"], "no");
}

#[test]
fn suppressed_groups_never_become_zero_or_a_complete_gap() {
    let (root, mut data) = setup(SLICES);
    data["head"]["groups"][1]["counts"] = Value::Null;
    let r = read(&root, &data, SLICES);
    assert_eq!(r["found"].as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(r["found"][0]["item"], "items / recall / east");
    assert_eq!(r["found"][0]["worse"], "only counted");
    assert!(r["open"][0]["why"].is_string());
    data["bases"][0]["groups"][0]["counts"] = Value::Null;
    let missing = read(&root, &data, SLICES);
    assert!(missing["found"][0]["before"][0]["value"].is_null());
    assert!(missing["found"][0]["before"][0]["why"].is_string());
}

#[test]
fn project_gap_limit_does_not_apply_to_a_success_rate() {
    use super::super::{commit, git, write};
    let (root, mut data) = setup(SLICES);
    write(
        &root,
        "harness/measures.toml",
        "[worst-slice-gap]\nlimit = {kind='worse',bad='above',over=0.2}\n",
    );
    let base = commit(&root, "main", None);
    git(&root, &["update-ref", "refs/remotes/origin/main", &base]);
    write(&root, "src/a.txt", "new change\n");
    let head = commit(&root, "feat/a", Some(&base));
    data["head"]["revision"] = json!(head);
    data["bases"][0]["revision"] = json!(base);
    data["head"]["groups"][1]["counts"] = json!([95, 100]);
    let custom = read(&root, &data, SLICES);
    assert_eq!(
        item(&custom, "items / recall / largest gap")["worse"],
        "yes",
        "{custom}"
    );
    for group in ["east", "west"] {
        assert_eq!(
            item(&custom, &format!("items / recall / {group}"))["worse"],
            "no"
        );
    }
}

#[test]
fn require_consistent_declared_groups_and_valid_public_counts() {
    let (root, data) = setup(SLICES);
    for (ptr, bad) in [
        ("/head/groups/0/counts", json!([4, 4])),
        ("/head/groups/0/counts", json!([6, 5])),
        ("/head/groups/0/name", json!("west")),
        ("/head/count", json!(1)),
        ("/bases/0/groups/0/name", json!("other")),
        ("/bases/0/minimum", json!(1)),
        ("/bases/0/outcome", json!("miss")),
        ("/bases/0/metric", json!("accuracy")),
    ] {
        let mut copy = data.clone();
        *copy.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(read(&root, &copy, SLICES)["outcome"], "unknown", "{ptr}");
    }
}
