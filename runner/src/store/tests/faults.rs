//! An error at each step, and folders that the store must not use.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::OnceLock;

use super::super::Kind;
use super::context;
use super::life::{add, assert_right, files, made, open, read};
use super::steps::{Plan, with};
use crate::fixture::{Files, Fixture, files_below};

/// A store with nine tables to join, in its second generation. It is made once and then copied:
/// each step of the work starts from it.
pub(super) fn prepare(root: &Path) {
    static MADE: OnceLock<Files> = OnceLock::new();
    let files = MADE.get_or_init(|| {
        let fixture = Fixture::new(&format!("store_prepared_{}", std::process::id()));
        make(fixture.root());
        let files = files_below(fixture.root());
        fs::remove_dir_all(fixture.root()).unwrap();
        files
    });
    drop(fs::remove_dir_all(root.join("harness")));
    for (name, body) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
}

fn make(root: &Path) {
    add(root, &made(0..2));
    open(root).clear(Kind::Commits);
    let store = open(root);
    let first = store.rows(Kind::Commits, &context());
    for number in 0..8 {
        store.add(&first, &made([number]));
    }
}

/// Reads, adds and tidies. It returns how many rows it says it has added.
pub(super) fn run(root: &Path) -> u64 {
    let store = open(root);
    let rows = store.rows(Kind::Commits, &context());
    assert_right(&rows);
    store.add(&rows, &made(100..110));
    store.finish().added
}

/// What was there stays there, whatever happened, and a later run repairs the rest.
pub(super) fn assert_kept(root: &Path, added: u64, what: &str) {
    let rows = read(root);
    assert_right(&rows);
    let expected = if added > 0 { 18 } else { 8 };
    assert!(rows.len() >= expected, "{what}: {} rows", rows.len());
    assert_eq!(run(root), 10, "{what}");
    assert_eq!(read(root).len(), 18, "{what}");
}

/// Calls `at_step` with a folder and 0, 1, 2 and so on, in eight threads, until it returns false:
/// then the work had no such step.
pub(super) fn each_step(root: &Path, at_step: &(dyn Fn(&Path, usize) -> bool + Sync)) {
    std::thread::scope(|scope| {
        for first in 0..8 {
            scope.spawn(move || {
                let root = root.join(first.to_string());
                fs::create_dir_all(&root).unwrap();
                let last = (first..).step_by(8).find(|&at| !at_step(&root, at));
                assert!(last.unwrap() > 40, "too few steps");
            });
        }
    });
}

#[test]
fn an_error_at_any_step_loses_nothing() {
    let fixture = Fixture::new("store_error_at_any_step");
    let plans: [fn(usize) -> Plan; 3] = [
        |at| Plan::FailOnce(at, ErrorKind::PermissionDenied),
        |at| Plan::FailOnce(at, ErrorKind::NotFound),
        |at| Plan::FailFrom(at, ErrorKind::StorageFull),
    ];
    for plan in plans {
        each_step(fixture.root(), &|root, at| {
            prepare(root);
            let mut added = 0;
            let failed = with(plan(at), || added = run(root));
            // "Not found" for something that is there makes the store look new. Then the rows go
            // where nobody reads: lost, and not wrong.
            let is_lost = matches!(plan(at), Plan::FailOnce(_, ErrorKind::NotFound));
            let sure = if is_lost { 0 } else { added };
            assert_kept(root, sure, &format!("{:?}", plan(at)));
            failed
        });
    }
}

#[test]
fn an_error_while_a_kind_is_emptied_leaves_it_full_or_empty() {
    let fixture = Fixture::new("store_error_while_emptied");
    let root = fixture.root();
    for at in 0.. {
        prepare(root);
        let plan = Plan::FailFrom(at, ErrorKind::PermissionDenied);
        let mut notes = Vec::new();
        let failed = with(plan, || {
            let store = open(root);
            store.clear(Kind::Commits);
            notes = store.finish().notes;
        });
        let left = read(root);
        assert_right(&left);
        assert!([0, 8].contains(&left.len()), "{at}: {}", left.len());
        assert!(left.is_empty() || !notes.is_empty(), "{at}: nobody said so");
        if !failed {
            assert!(left.is_empty());
            break;
        }
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_the_path_turns_the_store_off() {
    let fixture = Fixture::new("store_link_in_path");
    let places = [
        "harness",
        "harness/store",
        "harness/store/v1",
        "harness/store/v1/commits-2",
    ];
    for (number, place) in places.into_iter().enumerate() {
        let root = &fixture.root().join(number.to_string());
        let target = fixture.root().join(format!("target-{number}"));
        fs::create_dir_all(root).unwrap();
        add(root, &made(0..5));
        fs::rename(root.join(place), &target).unwrap();
        std::os::unix::fs::symlink(&target, root.join(place)).unwrap();
        let before = files(&target, "tab");
        let store = open(root);
        let rows = store.rows(Kind::Commits, &context());
        assert!(rows.is_empty(), "{place}");
        store.add(&rows, &made(5..9));
        store.clear(Kind::Commits);
        let report = store.finish();
        assert_eq!((report.added, report.notes.len()), (0, 1), "{report:?}");
        assert!(report.notes[0].contains("store off"), "{report:?}");
        assert_eq!(files(&target, "tab"), before);
    }
}

/// A link in the place of a table, or a pipe, which would never end.
#[cfg(unix)]
#[test]
fn a_table_that_is_no_file_is_left_alone() {
    let fixture = Fixture::new("store_table_is_no_file");
    let root = fixture.root();
    add(root, &made(0..5));
    let table = files(root, "tab")[0].clone();
    let away = root.join("away.tab");
    fs::copy(&table, &away).unwrap();
    std::os::unix::fs::symlink(&away, table.with_file_name("link.tab")).unwrap();
    let pipe = table.with_file_name("pipe.tab");
    let made_pipe = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made_pipe.unwrap().success());
    let store = open(root);
    assert_eq!(store.rows(Kind::Commits, &context()).len(), 5);
    assert_eq!(store.finish().notes.len(), 2);
    assert!(away.exists());
}

#[cfg(unix)]
#[test]
fn a_store_without_permission_to_write_is_still_read() {
    use std::os::unix::fs::PermissionsExt as _;
    let fixture = Fixture::new("store_no_permission");
    let root = fixture.root();
    add(root, &made(0..5));
    let folder = files(root, "tab")[0].parent().unwrap().to_owned();
    let allow = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(&folder, 0o555);
    let store = open(root);
    let rows = store.rows(Kind::Commits, &context());
    assert_eq!(rows.len(), 5);
    store.add(&rows, &made(5..9));
    store.add(&rows, &made(9..12));
    let report = store.finish();
    assert_eq!((report.added, report.notes.len()), (0, 1), "{report:?}");
    allow(&folder, 0o000);
    let blind = open(root);
    assert!(blind.rows(Kind::Commits, &context()).is_empty());
    assert_eq!(blind.finish().notes.len(), 1);
    allow(&folder, 0o755);
    assert_eq!(read(root).len(), 5);
}

#[test]
fn an_io_failure_cannot_resolve_a_conflict_between_dated_lists() {
    use crate::store::{Key, StoreFolder, newest, publish_snapshot};
    let fixture = Fixture::new("lists_io");
    let store = StoreFolder::below(fixture.root());
    for i in [1, 2] {
        let rows = std::collections::BTreeMap::from([(Key::of_name("p"), vec![i])]);
        publish_snapshot(&store, "packages", "2026-03-03", &rows).unwrap();
    }
    for at in 0..500 {
        let mut selected = false;
        let injected = with(Plan::FailOnce(at, ErrorKind::PermissionDenied), || {
            selected = matches!(newest(&store, "packages"), Ok(Some(_)));
        });
        assert!(!selected, "one side disappeared at step {at}");
        if !injected {
            return;
        }
    }
    panic!("never reached a full read");
}
