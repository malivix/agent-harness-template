//! Each refresh stands on its own. The reader may see an earlier complete set.
use super::{newest, publish_snapshot};
use crate::fixture::Fixture;
use crate::store::{Key, Kind, StoreFolder};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SOURCE: &str = "packages";

fn files(root: &Path, ext: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if root.is_dir() {
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(files(&path, ext));
            } else if path.extension().is_some_and(|e| e == ext) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn rows(i: u8) -> BTreeMap<Key, Vec<u8>> {
    BTreeMap::from([
        (Key::of_name("latest"), vec![i]),
        (Key::of_name(&format!("item-{i}")), vec![i]),
    ])
}

#[test]
fn ten_refreshes_never_mix_or_revive_withdrawn_packages() {
    let fixture = Fixture::new("dated_lists");
    let store = StoreFolder::below(fixture.root());
    let place = store.kind(Kind::Outside);
    let mut last_table = None;
    for i in 1..=10 {
        let day = format!("2026-03-{i:02}");
        let before = files(&place, "tab");
        publish_snapshot(&store, SOURCE, &day, &rows(i)).unwrap();
        let data = newest(&store, SOURCE).unwrap().unwrap();
        assert_eq!(data.date, day);
        assert_eq!(data.source, SOURCE);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows.get(&Key::of_name("latest")), Some(&[i][..]));
        assert!(
            data.rows
                .get(&Key::of_name(&format!("item-{}", i - 1)))
                .is_none()
        );
        last_table = files(&place, "tab")
            .into_iter()
            .find(|f| !before.contains(f));
    }
    std::fs::remove_file(last_table.unwrap()).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-09");
    let ninth = files(&place, "list")
        .into_iter()
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("2026-03-09-")
        })
        .unwrap();
    std::fs::write(ninth, b"{").unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-08");
}

#[test]
fn an_absent_source_is_not_an_empty_snapshot() {
    let fixture = Fixture::new("no_list");
    let store = StoreFolder::below(fixture.root());
    assert!(newest(&store, SOURCE).unwrap().is_none());
    assert!(!store.path().exists());
    publish_snapshot(&store, SOURCE, "2026-02-02", &rows(1)).unwrap();
    publish_snapshot(&store, SOURCE, "2026-02-03", &BTreeMap::new()).unwrap();
    let data = newest(&store, SOURCE).unwrap().unwrap();
    assert_eq!(data.date, "2026-02-03");
    assert!(data.rows.is_empty());
    assert!(newest(&store, "other").unwrap().is_none());
}

#[test]
fn source_and_date_select_only_a_complete_publication() {
    let fixture = Fixture::new("list_sources");
    let store = StoreFolder::below(fixture.root());
    for name in [SOURCE, "other"] {
        for day in ["2026-03-02", "2026-03-01", "2026-03-02"] {
            publish_snapshot(&store, name, day, &rows(if name == SOURCE { 1 } else { 2 })).unwrap();
        }
    }
    for (name, i) in [(SOURCE, 1), ("other", 2)] {
        let data = newest(&store, name).unwrap().unwrap();
        assert_eq!(data.date, "2026-03-02");
        assert_eq!(data.rows.get(&Key::of_name("latest")), Some(&[i][..]));
    }
    for day in [
        "2026-02-29",
        "2026-3-01",
        "2026-01-01T00:00:00Z",
        "../other",
    ] {
        publish_snapshot(&store, SOURCE, day, &rows(3)).unwrap_err();
    }
}

#[test]
fn same_day_writers_must_agree() {
    let fixture = Fixture::new("list_writers");
    let store = StoreFolder::below(fixture.root());
    std::thread::scope(|scope| {
        for i in [1, 2, 2, 1] {
            let s = &store;
            scope.spawn(move || publish_snapshot(s, SOURCE, "2026-03-02", &rows(i)).unwrap());
        }
    });
    newest(&store, SOURCE).unwrap_err();
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(3)).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-03");
}

#[test]
fn the_size_limit_includes_complete_manifests_but_no_unrelated_documents() {
    use crate::store::evict;
    let fixture = Fixture::new("dated_lists_size");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-03", &BTreeMap::new()).unwrap();
    let paths = files(store.path(), "list");
    let ours = paths.first().unwrap();
    let other = ours.with_file_name("shopping.list");
    std::fs::write(&other, b"mine").unwrap();
    evict::evict(&store, 0).unwrap();
    assert!(other.is_file());
    assert!(!ours.exists());
    assert!(newest(&store, SOURCE).unwrap().is_none());
}

#[test]
fn a_manifest_is_used_and_aged_with_its_tables() {
    use crate::store::evict;
    use std::time::{Duration, SystemTime};
    let fixture = Fixture::new("dated_lists_aging");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-04", &rows(1)).unwrap();
    let path = files(store.path(), "list").pop().unwrap();
    let f = std::fs::File::options().write(true).open(&path).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_hours(31 * 24))
        .unwrap();
    assert!(newest(&store, SOURCE).unwrap().is_some());
    evict::evict(&store, u64::MAX).unwrap();
    assert!(
        path.metadata()
            .unwrap()
            .modified()
            .unwrap()
            .elapsed()
            .unwrap()
            < Duration::from_hours(1)
    );
}

#[test]
fn one_missing_piece_loses_the_entire_newer_list() {
    let fixture = Fixture::new("dated_lists_parts");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(1)).unwrap();
    let before = files(store.path(), "tab");
    let all = BTreeMap::from([
        (Key::of_name("a"), vec![2; 4 << 20]),
        (Key::of_name("b"), vec![3; 4 << 20]),
    ]);
    publish_snapshot(&store, SOURCE, "2026-03-04", &all).unwrap();
    let pieces: Vec<_> = files(store.path(), "tab")
        .into_iter()
        .filter(|p| !before.contains(p))
        .collect();
    assert_eq!(pieces.len(), 2);
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-04");
    std::fs::remove_file(pieces.first().unwrap()).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-03");
}

#[test]
fn copied_or_miscounted_tables_are_never_combined() {
    let fixture = Fixture::new("dated_lists_mixed");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(1)).unwrap();
    let old = files(store.path(), "tab").pop().unwrap();
    publish_snapshot(&store, SOURCE, "2026-03-04", &rows(2)).unwrap();
    let current = files(store.path(), "tab")
        .into_iter()
        .find(|f| *f != old)
        .unwrap();
    std::fs::copy(&old, &current).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-03");
    publish_snapshot(&store, SOURCE, "2026-03-04", &rows(2)).unwrap();
    let latest = files(store.path(), "list").pop().unwrap();
    let mut m: super::Manifest = serde_json::from_slice(&std::fs::read(&latest).unwrap()).unwrap();
    std::fs::remove_file(&latest).unwrap();
    m.count += 1;
    let bytes = serde_json::to_vec(&m).unwrap();
    let path = latest.with_file_name(super::filename(&m.date, &bytes));
    std::fs::write(path, bytes).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-03");
}

#[test]
fn an_unusual_source_is_data_only() {
    let fixture = Fixture::new("dated_lists_source");
    let store = StoreFolder::below(fixture.root());
    let name = "../not-a-folder";
    publish_snapshot(&store, name, "2026-03-03", &rows(1)).unwrap();
    let list = newest(&store, name).unwrap().unwrap();
    assert_eq!(list.source, name);
    assert!(
        files(store.path(), "list")
            .iter()
            .all(|p| !p.to_string_lossy().contains("not-a-folder"))
    );
}

fn age_lists(store: &StoreFolder) {
    use std::time::{Duration, SystemTime};
    for path in files(store.path(), "list") {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_hours(31 * 24))
            .unwrap();
    }
}

#[test]
fn an_unread_list_expires_without_a_history_write() {
    let fixture = Fixture::new("dated_lists_expire");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(1)).unwrap();
    age_lists(&store);
    publish_snapshot(&store, "new-source", "2026-03-04", &rows(2)).unwrap();
    assert!(newest(&store, SOURCE).unwrap().is_none());
}

#[test]
fn neither_side_of_a_conflict_is_preferred_after_cleanup() {
    use crate::store::evict;
    let fixture = Fixture::new("dated_lists_conflict");
    let store = StoreFolder::below(fixture.root());
    for i in [1, 2] {
        publish_snapshot(&store, SOURCE, "2026-03-03", &rows(i)).unwrap();
    }
    age_lists(&store);
    newest(&store, SOURCE).unwrap_err();
    evict::evict(&store, u64::MAX).unwrap();
    newest(&store, SOURCE).unwrap_err();
}

#[test]
fn a_manifest_needs_a_known_format_even_when_the_list_is_empty() {
    let fixture = Fixture::new("dated_lists_version");
    let store = StoreFolder::below(fixture.root());
    let day = "2026-03-03";
    publish_snapshot(&store, SOURCE, day, &BTreeMap::new()).unwrap();
    let path = files(store.path(), "list").pop().unwrap();
    let mut m: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    std::fs::remove_file(&path).unwrap();
    for format in [None, Some(1234)] {
        let obj = m.as_object_mut().unwrap();
        obj.remove("format");
        if let Some(number) = format {
            obj.insert("format".into(), serde_json::json!(number));
        }
        let bytes = serde_json::to_vec(&m).unwrap();
        let other = path.with_file_name(super::filename(day, &bytes));
        std::fs::write(&other, bytes).unwrap();
        assert!(newest(&store, SOURCE).unwrap().is_none());
        std::fs::remove_file(other).unwrap();
    }
}

#[test]
fn one_budget_includes_the_manifests_and_the_failed_attempts() {
    let fixture = Fixture::new("dated_lists_budget");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-01", &rows(1)).unwrap();
    let bytes = |suffix| {
        files(store.path(), suffix)
            .iter()
            .map(|p| p.metadata().unwrap().len())
            .sum::<u64>()
    };
    let exact = bytes("list") + bytes("tab");
    assert!(super::limited(&store, SOURCE, exact).unwrap().is_some());
    super::limited(&store, SOURCE, exact - 1).unwrap_err();
    let old = files(store.path(), "tab").pop().unwrap();
    publish_snapshot(&store, SOURCE, "2026-03-02", &rows(2)).unwrap();
    let recent = files(store.path(), "tab")
        .into_iter()
        .find(|p| *p != old)
        .unwrap();
    std::fs::remove_file(recent).unwrap();
    super::limited(&store, SOURCE, exact).unwrap_err();
    assert!(
        super::limited(&store, SOURCE, bytes("list") + bytes("tab"))
            .unwrap()
            .is_some()
    );
}

#[test]
fn republishing_the_same_data_renews_a_cold_table() {
    use std::time::{Duration, SystemTime};
    let fixture = Fixture::new("dated_lists_reuse");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(1)).unwrap();
    let path = files(store.path(), "tab").pop().unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_hours(31 * 24))
        .unwrap();
    publish_snapshot(&store, SOURCE, "2026-03-03", &rows(1)).unwrap();
    assert!(newest(&store, SOURCE).unwrap().is_some());
}

#[test]
fn the_manifest_must_fit_before_publishing_any_piece() {
    let fixture = Fixture::new("dated_lists_hold");
    let store = StoreFolder::below(fixture.root());
    super::write_with_limit(&store, SOURCE, "2026-03-03", &rows(1), 200).unwrap_err();
    assert_eq!(files(store.path(), "tab"), Vec::<PathBuf>::new());
}

fn large(i: u8) -> BTreeMap<Key, Vec<u8>> {
    BTreeMap::from([(Key::of_name("p"), vec![i; 9_000])])
}

#[test]
fn a_new_list_that_fits_cannot_evict_itself() {
    let fixture = Fixture::new("dated_lists_fit");
    let store = StoreFolder::below(fixture.root());
    super::write_with_limit(&store, SOURCE, "2026-03-02", &large(1), 10_000).unwrap();
    super::write_with_limit(&store, SOURCE, "2026-03-03", &large(2), 10_000).unwrap();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-03");
}

#[test]
fn no_successful_conflicting_publish_can_leave_an_arbitrary_answer() {
    let fixture = Fixture::new("dated_lists_conflicting_size");
    let store = StoreFolder::below(fixture.root());
    super::write_with_limit(&store, SOURCE, "2026-03-03", &large(1), 15_000).unwrap();
    if super::write_with_limit(&store, SOURCE, "2026-03-03", &large(2), 15_000).is_ok() {
        newest(&store, SOURCE).unwrap_err();
    } else {
        let first = newest(&store, SOURCE).unwrap().unwrap();
        assert_eq!(first.rows.get(&Key::of_name("p")).unwrap()[0], 1);
    }
}

#[test]
fn a_table_too_large_to_read_does_not_spend_the_read_allowance() {
    let fixture = Fixture::new("dated_lists_large");
    let store = StoreFolder::below(fixture.root());
    publish_snapshot(&store, SOURCE, "2026-03-01", &rows(1)).unwrap();
    let old = files(store.path(), "tab").pop().unwrap();
    publish_snapshot(&store, SOURCE, "2026-03-02", &rows(2)).unwrap();
    let new = files(store.path(), "tab")
        .into_iter()
        .find(|p| *p != old)
        .unwrap();
    std::fs::File::options()
        .write(true)
        .open(new)
        .unwrap()
        .set_len(crate::store::table::LARGEST as u64 + 1)
        .unwrap();
    assert_eq!(
        super::limited(&store, SOURCE, 4096).unwrap().unwrap().date,
        "2026-03-01"
    );
}

#[test]
fn a_failed_write_preserves_the_previous_complete_list() {
    use crate::store::{folder::context_folder, generation};
    let fixture = Fixture::new("dated_lists_interrupted");
    let store = StoreFolder::below(fixture.root());
    super::write_with_limit(&store, SOURCE, "2026-03-02", &large(1), 10_000).unwrap();
    let newer = large(2);
    let id = super::context(
        SOURCE,
        "2026-03-03",
        newer.iter().map(|(k, v)| (k, v.as_slice())),
    );
    let root = store
        .kind(Kind::Outside)
        .join(generation::newest(&store, Kind::Outside).unwrap());
    std::fs::write(root.join(context_folder(&id)), "unavailable").unwrap();
    super::write_with_limit(&store, SOURCE, "2026-03-03", &newer, 10_000).unwrap_err();
    assert_eq!(newest(&store, SOURCE).unwrap().unwrap().date, "2026-03-02");
}
