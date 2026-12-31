//! A trusted build has to describe both real files before a size can be compared.
use super::{Reason, load};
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
    assert_eq!(
        super::answer::data(&request, load).unwrap_err(),
        Reason::OtherTree
    );
    let output = ".git/harness/builds";
    root.write(&format!("{output}/{head}/{ITEM}"), "hello");
    root.write(&format!("{output}/{base}/{ITEM}"), "old");
    let report = json!({"format":1,"complete":true,"head":head,"bases":[base],"artifacts":[entry(&head,5),entry(&base,3)]});
    root.write(&format!("{output}/sizes.json"), &report.to_string());
    assert_eq!(
        super::answer::data(&request, load).unwrap_err(),
        crate::engine::answer::Reason::OtherTree
    );
    super::answer::data(
        &crate::adapters::Request {
            tree: head,
            ..request
        },
        load,
    )
    .unwrap();
}

fn scripts() -> Value {
    let build = |revision: &str, raw: u64| {
        json!({
            "revision":revision, "settings":{"bundler":"esbuild","version":"0.27.4","target":"es2020",
            "options":["--minify"],"compressor":"gzip 1.13","flags":["-9","-n","-c"]},
            "files":[{"path":format!("{revision}.js"),"raw":raw,"gzip":46,"sha256":format!("{raw:064x}")},
            {"path":"shared.mjs","raw":200,"gzip":90,"sha256":"b".repeat(64)}],
            "pages":[{"entry":"app.ts","files":[0,1]},{"entry":"other.ts","files":[1]}]
        })
    };
    json!({"format":1,"complete":true,"head":"head","bases":["a","b"],
        "builds":[build("head",100),build("a",80),build("b",89)]})
}

fn page(temp: &Fixture, data: &Value, key: &str) -> Option<super::Sizes> {
    temp.write("scripts.json", &data.to_string());
    super::scripts::load(temp.root(), "head", &["a".into(), "b".into()])
        .ok()?
        .get(key)?
        .clone()
        .ok()
}

#[test]
fn shared_outputs_and_changed_filenames_keep_their_page() {
    let dir = Fixture::new("scripts-shared");
    let mut data = scripts();
    assert_eq!(page(&dir, &data, "app.ts#raw"), Some((300, vec![280, 289])));
    assert_eq!(
        page(&dir, &data, "app.ts#gzip"),
        Some((136, vec![136, 136]))
    );
    data["builds"][1]["pages"][0]["files"] = Value::Null;
    assert!(page(&dir, &data, "app.ts#raw").is_none());
    assert_eq!(
        page(&dir, &data, "other.ts#raw"),
        Some((200, vec![200, 200]))
    );
}

#[test]
fn every_build_uses_the_same_tools_and_settings() {
    let dir = Fixture::new("scripts-settings");
    for (field, val) in [
        ("bundler", json!("other")),
        ("version", json!("0.25.0")),
        ("target", json!("es5")),
        ("options", json!([])),
        ("compressor", json!("other")),
        ("flags", json!(["-8"])),
    ] {
        let mut data = scripts();
        data["builds"][2]["settings"][field] = val;
        assert!(page(&dir, &data, "app.ts#gzip").is_none(), "{field}");
    }
}

#[test]
fn a_repeated_or_unlisted_file_cannot_change_a_size() {
    let dir = Fixture::new("scripts-names");
    for val in [json!([1, 1]), json!([0, 2]), json!([])] {
        let mut data = scripts();
        data["builds"][0]["pages"][0]["files"] = val;
        assert!(page(&dir, &data, "app.ts#raw").is_none());
    }
    for (key, val) in [
        ("path", json!("shared.mjs")),
        ("path", json!("../out.js")),
        ("raw", json!(u64::MAX)),
        ("sha256", json!("short")),
    ] {
        let mut data = scripts();
        data["builds"][0]["files"][0][key] = val;
        assert!(page(&dir, &data, "app.ts#raw").is_none(), "{key}");
    }
    for (key, val) in [
        ("complete", json!(false)),
        ("head", json!("wrong")),
        ("bases", json!(["b", "a"])),
    ] {
        let mut data = scripts();
        data[key] = val;
        assert!(page(&dir, &data, "app.ts#raw").is_none(), "{key}");
    }
}

#[test]
fn the_same_output_cannot_have_two_lengths() {
    let dir = Fixture::new("scripts-consistency");
    let mut data = scripts();
    data["builds"][1]["files"][0]["sha256"] = data["builds"][0]["files"][0]["sha256"].clone();
    assert!(page(&dir, &data, "app.ts#raw").is_none());
}
#[test]
fn repeated_unsupported_settings_and_impossible_transfers_are_unknown() {
    let dir = Fixture::new("scripts-format");
    for (field, val) in [("version", "latest"), ("compressor", "bad-gzip unknown")] {
        let mut data = scripts();
        for build in data["builds"].as_array_mut().unwrap() {
            build["settings"][field] = json!(val);
        }
        assert!(page(&dir, &data, "app.ts#raw").is_none());
    }
    for value in [1, 10_000_000] {
        let mut data = scripts();
        data["builds"][0]["files"][0]["gzip"] = json!(value);
        assert!(page(&dir, &data, "app.ts#gzip").is_none());
    }
}

#[test]
fn an_interrupted_rebuild_invalidates_the_last_export() {
    let dir = Fixture::new("scripts-interrupted");
    let data = scripts();
    assert!(page(&dir, &data, "app.ts#raw").is_some());
    dir.write("scripts.pending", "pending");
    assert!(page(&dir, &data, "app.ts#raw").is_none());
}

fn repeated_pair() -> Value {
    let pair = |revision: &str, second: &str| {
        let copy = |id: u64, hash: &str| {
            json!({"run":id+10,"root":id+20,"user":id+30,"started_ns":id+40,
            "elapsed_ns":99,"bytes":42,"sha256":hash.repeat(64)})
        };
        json!({"revision":revision,"item":ITEM,"compiler":"rustc","version":"1.100.1","settings_sha256":"a".repeat(64),
            "copies":[copy(1,"c"),copy(2,second)]})
    };
    json!({"format":1,"producer":"repeat-builds/1","complete":true,"head":"head","bases":["a","b"],
        "artifacts":[pair("b","d"),pair("head","e"),pair("a","c")]})
}

fn repeated_result(dir: &Fixture, doc: &Value) -> Result<(u64, Vec<u64>), Reason> {
    dir.write("repeat.json", &doc.to_string());
    super::repeat::load(dir.root(), "head", &["a".into(), "b".into()])?
        .remove(ITEM)
        .ok_or(Reason::ItemLeftOut)?
}

#[test]
fn matching_lengths_do_not_imply_identical_outputs() {
    let dir = Fixture::new("same-length");
    assert_eq!(repeated_result(&dir, &repeated_pair()), Ok((0, vec![1, 0])));
}

#[test]
fn an_unvaried_or_incomplete_second_build_is_never_an_answer() {
    let dir = Fixture::new("same-root");
    for key in ["run", "root", "user", "started_ns"] {
        let mut doc = repeated_pair();
        let pair = &mut doc["artifacts"][1]["copies"];
        pair[1][key] = pair[0][key].clone();
        assert!(repeated_result(&dir, &doc).is_err(), "{key}");
    }
    for (field, val) in [
        ("elapsed_ns", json!(0)),
        ("sha256", json!("unreported")),
        ("bytes", json!(0)),
    ] {
        let mut doc = repeated_pair();
        doc["artifacts"][1]["copies"][1][field] = val;
        assert!(repeated_result(&dir, &doc).is_err(), "{field}");
    }
    let mut inconsistent = repeated_pair();
    inconsistent["artifacts"][2]["copies"][0]["bytes"] = json!(70);
    assert_eq!(
        repeated_result(&dir, &inconsistent),
        Err(Reason::UnknownForm)
    );
    let mut missing = repeated_pair();
    missing["artifacts"][0]["copies"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert_eq!(repeated_result(&dir, &missing), Err(Reason::UnknownForm));
}

#[test]
fn a_new_build_recipe_is_not_a_reproducibility_regression() {
    let dir = Fixture::new("new-recipe");
    let mut doc = repeated_pair();
    doc["artifacts"][0]["settings_sha256"] = json!("d".repeat(64));
    assert_eq!(repeated_result(&dir, &doc), Err(Reason::UnclearLink));
}

#[test]
fn the_digest_reader_and_writer_share_the_same_maximum() {
    let dir = Fixture::new("max-output");
    let mut doc = repeated_pair();
    doc["artifacts"][1]["copies"][0]["bytes"] = json!(1u64 << 32);
    assert_eq!(repeated_result(&dir, &doc), Ok((0, vec![1, 0])));
    doc["artifacts"][1]["copies"][0]["bytes"] = json!((1u64 << 32) + 1);
    assert_eq!(repeated_result(&dir, &doc), Err(Reason::UnknownForm));
}
