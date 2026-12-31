use super::{Reason, SOURCE, StoreFolder, import};
use crate::fixture::Fixture;
use crate::store::{Key, codec::outside, newest};
use serde_json::{Value, json};

const TODAY: &str = "2026-12-30";
fn example() -> Value {
    let releases = json!([
        {"version":"1", "date":"2026-06-24", "stable":true, "withdrawn":false},
        {"version":"2", "date":"2026-12-22", "stable":true, "withdrawn":false},
        {"version":"3", "date":"2026-12-23", "stable":true, "withdrawn":false}
    ]);
    json!({"format":1, "date":TODAY, "complete":true, "packages":[
        {"registry":"cargo", "name":"sample", "releases":releases},
        {"registry":"pypi", "name":"Sample", "releases":[releases[0]]}
    ]})
}

#[test]
fn an_older_version_cannot_change_status_even_if_both_targets_stay_the_same() {
    let f = Fixture::new("dated_conflict");
    let file = "harness/releases.json";
    let original = example();
    f.write(file, &original.to_string());
    assert_eq!(import(f.root(), TODAY), Ok(4));
    for field in ["stable", "withdrawn"] {
        let mut changed = original.clone();
        changed["packages"][0]["releases"][0][field] = json!(field == "withdrawn");
        f.write(file, &changed.to_string());
        assert_eq!(import(f.root(), TODAY), Err(Reason::UnclearLink));
    }
}

#[test]
fn the_same_name_in_two_registries_keeps_its_own_dates() {
    let f = Fixture::new("dated_import");
    let mut list = example();
    let write = |input: &Value| {
        f.write("harness/releases.json", &input.to_string());
        import(f.root(), TODAY)
    };
    assert_eq!(write(&list), Ok(4));
    list["packages"][0]["releases"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(write(&list), Ok(4));
    let folder = StoreFolder::below(f.root());
    let snapshot = newest(&folder, SOURCE).unwrap().unwrap();
    let dates = |key| outside::decode(snapshot.rows.get(&Key::of_name(key)).unwrap()).unwrap();
    assert_eq!(
        dates("cargo/sample@1"),
        ["2026-06-24", "2026-12-23", "2026-12-22", "true", "false"]
    );
    assert_eq!(
        dates("pypi/sample@1"),
        ["2026-06-24", "2026-06-24", "2026-06-24", "true", "false"]
    );
    assert_eq!(snapshot.date, TODAY);
    list["packages"][0]["releases"][0]["withdrawn"] = json!(true);
    write(&list).unwrap_err();
    assert_eq!(
        newest(&folder, SOURCE).unwrap().unwrap().rows.context(),
        snapshot.rows.context()
    );
}

#[test]
fn no_bad_import_replaces_yesterday_or_publishes_a_prefix() {
    let f = Fixture::new("dated_incomplete");
    let file = "harness/releases.json";
    let mut old = example();
    old["date"] = json!("2026-12-29");
    f.write(file, &old.to_string());
    assert_eq!(import(f.root(), "2026-12-29"), Ok(4));
    assert_eq!(import(f.root(), TODAY), Err(Reason::ListTooOld));
    let mut duplicate = example()["packages"].clone();
    duplicate.as_array_mut().unwrap().push(json!({"registry":"pypi","name":"sample","releases":[{"version":"4","date":"2026-12-20","stable":true,"withdrawn":false}]}));
    for (field, bad) in [
        ("/format", json!(2)),
        ("/date", json!("2026-12-31")),
        ("/complete", json!(false)),
        ("/packages", json!([])),
        ("/packages", duplicate),
        ("/packages/1/registry", json!("private")),
        ("/packages/1/name", json!("../other")),
        ("/packages/1/releases", json!([])),
        ("/packages/1/releases/0/date", json!("2025-02-29")),
        ("/packages/1/releases/0/version", json!("a@b")),
    ] {
        let mut list = example();
        *list.pointer_mut(field).unwrap() = bad;
        f.write(file, &list.to_string());
        assert!(import(f.root(), TODAY).is_err(), "{field}");
    }
    for text in ["", "{", "{}", &format!("{}[]", example())] {
        f.write(file, text);
        import(f.root(), TODAY).unwrap_err();
    }
    let snapshot = newest(&StoreFolder::below(f.root()), SOURCE)
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.date, "2026-12-29");
}

#[test]
fn never_follow_a_link_to_an_export() {
    let f = Fixture::new("dated_link");
    f.write("other/releases.json", &example().to_string());
    let dir = f.root().join("harness");
    std::os::unix::fs::symlink("other", &dir).unwrap();
    import(f.root(), TODAY).unwrap_err();
    std::fs::remove_file(&dir).unwrap();
    std::fs::create_dir(&dir).unwrap();
    std::os::unix::fs::symlink("../other/releases.json", dir.join("releases.json")).unwrap();
    import(f.root(), TODAY).unwrap_err();
}

#[test]
fn an_earlier_conflict_cannot_block_a_new_day() {
    let f = Fixture::new("dated_recovery");
    let folder = StoreFolder::below(f.root());
    let file = "harness/releases.json";
    let mut list = example();
    f.write(file, &list.to_string());
    import(f.root(), TODAY).unwrap();
    crate::store::publish_snapshot(&folder, SOURCE, TODAY, &std::collections::BTreeMap::new())
        .unwrap();
    import(f.root(), TODAY).unwrap_err();
    list["date"] = json!("2026-12-31");
    f.write(file, &list.to_string());
    assert_eq!(import(f.root(), "2026-12-31"), Ok(4));
}

#[test]
fn a_release_needs_named_fields_even_when_their_types_match() {
    let mut value = example();
    value["packages"][1]["releases"][0] = json!(["1", "2026-06-24", true, false]);
    super::records(value.to_string().as_bytes(), TODAY).unwrap_err();
    super::records(
        json!([1, TODAY, true, example()["packages"]])
            .to_string()
            .as_bytes(),
        TODAY,
    )
    .unwrap_err();
    let mut package = example();
    package["packages"][0] = json!(["cargo", "sample", example()["packages"][0]["releases"]]);
    super::records(package.to_string().as_bytes(), TODAY).unwrap_err();
}
