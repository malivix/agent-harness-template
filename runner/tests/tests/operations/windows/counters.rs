use super::{CACHE, LETTERS, item, json, read, setup};

#[test]
fn compare_the_same_handler_across_versions_with_uncertainty() {
    let (root, mut data) = setup(LETTERS);
    let r = read(&root, &data, LETTERS);
    let f = item(&r, "set aside");
    assert_eq!(f["value"]["number"], 0.05);
    assert_eq!(f["before"][0]["value"]["number"], 0.001);
    for expected in ["v1", "v2", "95% Wilson", "50 of 1000", "1 of 1000"] {
        assert!(f["text"].as_str().unwrap().contains(expected), "{f}");
    }
    assert_eq!(f["worse"], "only counted");
    assert_eq!(r["test_runs"]["tasks"]["received"], 1000);
    data["head"]["observation"]["aside"][1] = json!(0);
    assert_eq!(
        item(&read(&root, &data, LETTERS), "set aside")["worse"],
        "no"
    );
    for (ptr, n) in [("/head/observation", 3), ("/bases/0/observation", 0)] {
        let o = data.pointer_mut(ptr).unwrap();
        o["aside"][1] = json!(n);
        o["received"][1] = json!(10);
    }
    let small = read(&root, &data, LETTERS);
    let uncertain = item(&small, "set aside");
    assert_eq!(uncertain["worse"], "only counted", "{uncertain}");
    assert!(
        uncertain["text"].as_str().unwrap().contains("uncertain"),
        "{uncertain}"
    );
    assert_eq!(uncertain["value"]["number"], 0.3);
}

#[test]
fn a_project_comparison_cannot_turn_overlapping_intervals_into_an_alarm() {
    use super::super::super::{commit, git, write};
    let (root, mut data) = setup(LETTERS);
    write(
        &root,
        "harness/measures.toml",
        "[dead-letter-share]\nlimit = {kind='worse',bad='above',over=0.1}\n",
    );
    let base = commit(&root, "main", None);
    git(&root, &["update-ref", "refs/remotes/origin/main", &base]);
    write(&root, "src/a.txt", "test message rate\n");
    data["head"]["revision"] = json!(commit(&root, "feat/a", Some(&base)));
    data["bases"][0]["revision"] = json!(base);
    let check = |part, total| {
        let mut sample = data.clone();
        for (ptr, n) in [("/head/observation", part), ("/bases/0/observation", 0)] {
            let o = sample.pointer_mut(ptr).unwrap();
            o["aside"][1] = json!(n);
            o["received"][1] = json!(total);
        }
        item(&read(&root, &sample, LETTERS), "set aside")["worse"].clone()
    };
    assert_eq!(check(3, 10), "not known");
    assert_eq!(check(30, 100), "yes");
    assert_eq!(check(100, 1000), "no");
}

#[test]
fn cold_and_warm_caches_have_separate_histories() {
    let (root, mut data) = setup(CACHE);
    let r = read(&root, &data, CACHE);
    let f = item(&r, "warm / 1000 ms");
    assert_eq!(f["value"]["number"], 0.0);
    assert_eq!(f["before"][0]["value"]["number"], 0.99);
    assert_eq!(f["worse"], "no");
    assert_eq!(r["test_runs"]["tasks"]["misses"], 100);
    data["head"]["observation"]["phase"] = json!("cold");
    assert_eq!(read(&root, &data, CACHE)["outcome"], "unknown");
    data["bases"][0]["observation"]["phase"] = json!("cold");
    for k in ["hits", "misses"] {
        data["head"]["observation"][k][2] = json!(u32::MAX);
    }
    let maximum = read(&root, &data, CACHE);
    let cold = item(&maximum, "cold / 1000 ms");
    assert_eq!(cold["value"]["number"], 0.5);
    assert_eq!(cold["worse"], "no");
}

#[test]
fn reject_torn_counts_resets_and_unmatched_handlers() {
    for (row, ptr, value) in [
        (LETTERS, "/head/observation/aside/0", json!("v1")),
        (LETTERS, "/head/observation/received/1", json!(49)),
        (LETTERS, "/head/observation/received/1", json!(null)),
        (LETTERS, "/bases/0/service", json!("another")),
        (LETTERS, "/bases/0/observation/reset", json!(true)),
        (CACHE, "/head/observation/phase", json!("unknown")),
        (CACHE, "/head/observation/misses/2", json!(0)),
        (CACHE, "/head/observation/misses/1", json!(999)),
        (CACHE, "/bases/0/observation/hits/0", json!(1)),
        (
            CACHE,
            "/head/observation/hits",
            json!([[0, 1000, 8], [0, 1000, 8]]),
        ),
        (CACHE, "/head/observation/reset", json!(true)),
    ] {
        let (root, mut data) = setup(row);
        *data.pointer_mut(ptr).unwrap() = value;
        let r = read(&root, &data, row);
        assert_eq!(r["outcome"], "unknown", "{ptr} {r}");
    }
}
