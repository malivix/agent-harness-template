//! A trusted build has to describe both real files before a size can be compared.
use super::load;
use crate::fixture::Fixture;
use serde_json::{Value, json};
use std::os::unix::fs::symlink;
const ITEM: &str = "linux/app.zip";
fn entry(revision: &str, bytes: u64) -> Value {
    json!({"revision":revision,"item":ITEM,"bytes":bytes,
    "settings":{"target":"linux","compiler":"rustc","version":"1.100.0","options":["-O"],"format":"zip","kind":"package"}})
}
fn sample(test: &str) -> (Fixture, Value) {
    let temp = Fixture::new(test);
    temp.write("head/linux/app.zip", "hello");
    temp.write("base/linux/app.zip", "old");
    let report = json!({"format":1,"complete":true,"head":"head","bases":["base"],"artifacts":[entry("head",5),entry("base",3)]});
    (temp, report)
}
fn pair(temp: &Fixture, report: &Value) -> Option<(u64, Vec<u64>)> {
    temp.write("sizes.json", &report.to_string());
    let data = load(temp.root(), "head", &["base".into()]).ok()?;
    data.get(ITEM).cloned()?.ok()
}

#[test]
fn sizes_come_from_both_shipping_files() {
    let (temp, report) = sample("package-sizes-file");
    assert_eq!(pair(&temp, &report), Some((5, vec![3])));
    temp.write("head/linux/app.zip", "replaced");
    assert!(pair(&temp, &report).is_none());
}
#[test]
fn inputs_must_identify_the_requested_complete_build() {
    let (temp, report) = sample("package-sizes-revision");
    for (field, wrong) in [
        ("format", json!(2)),
        ("complete", json!(false)),
        ("head", json!("different")),
        ("bases", json!(["other"])),
        ("extra", json!(true)),
    ] {
        let mut data = report.clone();
        data[field] = wrong;
        assert!(pair(&temp, &data).is_none(), "{field}");
    }
    let mut repeated = report;
    repeated["artifacts"]
        .as_array_mut()
        .unwrap()
        .push(entry("head", 5));
    assert!(pair(&temp, &repeated).is_none());
}
#[test]
fn different_settings_or_debug_builds_do_not_pair() {
    let (temp, report) = sample("package-sizes-settings");
    for (key, value) in [
        ("compiler", json!("other")),
        ("version", json!("1.99")),
        ("options", json!(["-Os"])),
        ("kind", json!("stripped")),
        ("target", json!("other")),
        ("format", json!("tar")),
    ] {
        let mut data = report.clone();
        data["artifacts"][0]["settings"][key] = value;
        assert!(pair(&temp, &data).is_none(), "{key}");
    }
    let mut debug = report;
    for file in debug["artifacts"].as_array_mut().unwrap() {
        file["settings"]["kind"] = json!("debug");
    }
    assert!(pair(&temp, &debug).is_none());
}
#[test]
fn each_base_has_its_own_size_in_the_requested_order() {
    let (temp, mut report) = sample("package-sizes-bases");
    temp.write("other/linux/app.zip", "four");
    report["artifacts"]
        .as_array_mut()
        .unwrap()
        .push(entry("other", 4));
    report["bases"] = json!(["other", "base"]);
    temp.write("sizes.json", &report.to_string());
    let records = load(temp.root(), "head", &["other".into(), "base".into()]).unwrap();
    assert_eq!(records[ITEM], Ok((5, vec![4, 3])));
    assert!(pair(&temp, &report).is_none());
}
#[test]
fn a_link_to_an_artifact_is_not_an_artifact() {
    let (temp, report) = sample("package-sizes-links");
    let folder = temp.root().join("head/linux");
    let saved = temp.root().join("elsewhere");
    std::fs::rename(&folder, &saved).unwrap();
    symlink(&saved, &folder).unwrap();
    assert!(pair(&temp, &report).is_none());
}

#[test]
fn the_checkout_must_still_match_the_requested_revision() {
    let root = Fixture::new("package-sizes-checkout");
    root.git_init();
    root.write("a", "before");
    let base = root.commit("before");
    let request = crate::adapters::Request {
        tree: base.clone(),
        folder: root.root().to_string_lossy().into_owned(),
        bases: vec![base.clone()],
        ..Default::default()
    };
    root.write("a", "after");
    let head = root.commit("after");
    let output = ".git/harness/builds";
    root.write(&format!("{output}/{head}/{ITEM}"), "hello");
    root.write(&format!("{output}/{base}/{ITEM}"), "old");
    let report = json!({"format":1,"complete":true,"head":head,"bases":[base],"artifacts":[entry(&head,5),entry(&base,3)]});
    root.write(&format!("{output}/sizes.json"), &report.to_string());
    assert_eq!(
        super::answer::data(&request).unwrap_err(),
        crate::engine::answer::Reason::OtherTree
    );
    super::answer::data(&crate::adapters::Request {
        tree: head,
        ..request
    })
    .unwrap();
}
