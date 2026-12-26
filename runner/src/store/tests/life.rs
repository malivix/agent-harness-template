//! What a table goes through: written, read, joined with others, emptied and dropped.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::super::{Context, Key, Kind, Store, StoreFolder, StoreMode, StoredRows, evict, merge};
use super::context;
use crate::fixture::Fixture;

/// Multiplies the rounds of the long tests. A normal test run has no time for more.
const TIMES: &str = "HARNESS_TEST_STORE_TIMES";

const HOUR: Duration = Duration::from_hours(1);

pub(super) fn rounds(normal: u64) -> u64 {
    let times = std::env::var(TIMES).ok();
    normal * times.map_or(1, |times| times.parse().unwrap())
}

pub(super) fn open(root: &Path) -> Store {
    let max_bytes = 256 << 20;
    Store::open(root, StoreMode::On { max_bytes })
}

/// Made rows. The value follows from the key, so each reader can tell a wrong one.
pub(super) fn made(numbers: impl IntoIterator<Item = u32>) -> BTreeMap<Key, Vec<u8>> {
    numbers.into_iter().map(|number| row(number, 40)).collect()
}

pub(super) fn row(number: u32, least: usize) -> (Key, Vec<u8>) {
    let key = Key::of_name(&number.to_string());
    let length = least + usize::from(key.0[0]);
    let value = key.0.iter().copied().cycle().take(length).collect();
    (key, value)
}

/// Every row has the value that follows from its key.
pub(super) fn assert_right(rows: &StoredRows) {
    for (key, value) in rows.iter() {
        let same = value.iter().zip(key.0.iter().cycle()).all(|(a, b)| a == b);
        assert!(same, "a wrong value for {key:?}");
    }
    assert_eq!(rows.clashes(), 0);
}

pub(super) fn read(root: &Path) -> StoredRows {
    open(root).rows(Kind::Commits, &context())
}

pub(super) fn add(root: &Path, rows: &BTreeMap<Key, Vec<u8>>) {
    let store = open(root);
    let read = store.rows(Kind::Commits, &context());
    store.add(&read, rows);
    let report = store.finish();
    assert_eq!(report.notes, [""; 0]);
    assert_eq!(report.added, rows.len() as u64);
}

/// All files of the store with this ending.
pub(super) fn files(root: &Path, ending: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.join(".harness/store/v1")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|its| its == ending) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn age(path: &Path, by: Duration) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - by).unwrap();
}

fn keys(rows: &StoredRows) -> BTreeSet<Key> {
    rows.iter().map(|(key, _)| *key).collect()
}

#[test]
fn rows_come_back_in_a_later_run() {
    let fixture = Fixture::new("store_rows_come_back");
    let root = fixture.root();
    assert!(read(root).is_empty());
    assert!(!root.join(".harness").exists(), "reading makes no folder");
    add(root, &made(0..100));
    add(root, &made(100..130));
    let rows = read(root);
    assert_right(&rows);
    assert_eq!(rows.len(), 130);
    let other = Context::new(Kind::Commits, &[b"another Git"]);
    assert!(open(root).rows(Kind::Commits, &other).is_empty());
    assert!(open(root).rows(Kind::CommitLines, &context()).is_empty());
    let ignore = root.join(".harness/store/.gitignore");
    assert_eq!(fs::read_to_string(ignore).unwrap(), "*\n");
    assert_eq!(files(root, "part").len(), 0);
}

#[test]
fn the_place_of_a_table_is_the_one_of_the_design() {
    let fixture = Fixture::new("store_place_of_a_table");
    add(fixture.root(), &made(0..3));
    let table = &files(fixture.root(), "tab")[0];
    let place = table.strip_prefix(fixture.root()).unwrap();
    // Written apart from the code under test.
    let hex = |bytes: &[u8]| {
        let digits: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        digits.concat()
    };
    let bytes = fs::read(table).unwrap();
    let seal = &bytes[bytes.len() - 32..];
    let expected = Path::new(".harness/store/v1/commits-1/g00000001-00000000")
        .join(hex(&context().0[..8]))
        .join(format!("{}.tab", hex(&seal[..16])));
    assert_eq!(place, expected);
    assert_eq!(seal, crate::sha256::digest(&bytes[..bytes.len() - 32]));
    assert_eq!(bytes[..8], *b"HRNSTOR1");
    assert_eq!(bytes[8..16], [1, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(bytes[16..24], (bytes.len() as u64).to_le_bytes());
    assert_eq!(bytes[24..32], [3, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(bytes[32..64], context().0);
}

/// A table is compared with bytes that an earlier version wrote: who changes the form must raise
/// the version of the kind.
#[test]
fn the_bytes_of_a_table_stay_the_same() {
    let fixture = Fixture::new("store_bytes_stay");
    add(fixture.root(), &made(0..3));
    let name = files(fixture.root(), "tab")[0]
        .file_stem()
        .unwrap()
        .to_owned();
    assert_eq!(name, "3c9b6767ec9f2e17ad5235e967822977");
}

#[test]
fn more_than_eight_small_tables_become_one() {
    let fixture = Fixture::new("store_tables_become_one");
    let root = fixture.root();
    for start in 0..8 {
        add(root, &made(start * 10..start * 10 + 15));
    }
    assert_eq!(files(root, "tab").len(), 8);
    add(root, &made(500..501));
    assert_eq!(files(root, "tab").len(), 1);
    let rows = read(root);
    assert_right(&rows);
    let expected = made((0..85).chain([500]));
    assert!(keys(&rows).iter().eq(expected.keys()));
}

#[test]
fn large_tables_are_cut_and_not_joined_again() {
    let fixture = Fixture::new("store_large_tables");
    let root = fixture.root();
    let rows: BTreeMap<_, _> = (0..30).map(|number| row(number, 1 << 20)).collect();
    add(root, &rows);
    let sizes = || -> Vec<u64> {
        let tables = files(root, "tab");
        tables
            .iter()
            .map(|path| path.metadata().unwrap().len())
            .collect()
    };
    assert_eq!(sizes().len(), 5);
    assert!(sizes().iter().all(|&size| size <= 8 << 20), "{:?}", sizes());
    // Seven rows of 1 MiB fill a table: it is no small one, so nine such tables stay.
    for start in 1..=4 {
        let more = (start * 100..start * 100 + 7).map(|number| row(number, 1 << 20));
        add(root, &more.collect());
    }
    assert_eq!(sizes().len(), 9);
    assert_eq!(read(root).len(), 58);
}

#[test]
fn a_row_that_is_too_large_is_named_and_the_others_are_kept() {
    let fixture = Fixture::new("store_row_too_large");
    let store = open(fixture.root());
    let read_first = store.rows(Kind::Commits, &context());
    let mut rows = made(0..3);
    rows.insert(Key([9; 32]), vec![0; 64 << 20]);
    store.add(&read_first, &rows);
    let report = store.finish();
    let notes = report.notes;
    assert_eq!(report.added, 3, "only what is kept counts");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("1 rows are too large"), "{notes:?}");
    assert_eq!(read(fixture.root()).len(), 3);
}

#[test]
fn a_store_that_cannot_be_joined_still_drops_what_is_old() {
    let fixture = Fixture::new("store_evicts_without_joining");
    let root = fixture.root();
    let lines = Context::new(Kind::CommitLines, &[b"git"]);
    let store = open(root);
    store.add(&store.rows(Kind::CommitLines, &lines), &made(0..2));
    drop(store);
    let [old] = &files(root, "tab")[..] else {
        panic!("not one table");
    };
    age(old, HOUR * 24 * 40);
    let next = open(root);
    let first = next.rows(Kind::Commits, &context());
    for number in 0..9 {
        let rows = [
            row(number, 40),
            (Key([7; 32]), vec![0, u8::try_from(number).unwrap()]),
        ];
        next.add(&first, &BTreeMap::from(rows));
    }
    let notes = next.finish().notes;
    assert_eq!(notes, ["store: 1 keys had two values; it starts anew"]);
    assert!(!old.exists());
}

#[test]
fn a_false_row_empties_its_kind_and_no_other() {
    let fixture = Fixture::new("store_refute");
    let root = fixture.root();
    let lines = Context::new(Kind::CommitLines, &[b"git"]);
    add(root, &made(0..3));
    let store = open(root);
    store.add(&store.rows(Kind::CommitLines, &lines), &made(0..2));
    store.refute(Kind::Commits);
    assert_eq!(
        store.finish().notes,
        ["store: a stored row was false; it starts anew"]
    );
    assert!(read(root).is_empty());
    assert_eq!(open(root).rows(Kind::CommitLines, &lines).len(), 2);
    let off = Store::open(root, StoreMode::Off);
    off.refute(Kind::CommitLines);
    assert_eq!(off.finish().notes, [""; 0]);
    assert_eq!(open(root).rows(Kind::CommitLines, &lines).len(), 2);
}

#[test]
fn emptying_wins_against_a_run_that_still_writes() {
    let fixture = Fixture::new("store_emptying_wins");
    let root = fixture.root();
    add(root, &made(0..10));
    let slow = open(root);
    let old = slow.rows(Kind::Commits, &context());
    assert_eq!(old.len(), 10);
    let other = open(root);
    other.clear(Kind::Commits);
    assert_eq!(other.finish().notes, [""; 0]);
    assert!(read(root).is_empty());
    // The false row goes into the old generation, where nobody looks.
    slow.add(&old, &BTreeMap::from([(Key([1; 32]), b"false".to_vec())]));
    assert!(read(root).is_empty());
    add(root, &made(20..25));
    assert_eq!(read(root).len(), 5);
    // The end of a run that wrote something takes the old one away.
    assert_eq!(files(root, "tab").len(), 1);
}

#[test]
fn emptying_before_the_first_table_wins_too() {
    let fixture = Fixture::new("store_emptying_before_first");
    let root = fixture.root();
    let slow = open(root);
    let nothing = slow.rows(Kind::Commits, &context());
    open(root).clear(Kind::Commits);
    slow.add(&nothing, &made(0..3));
    assert!(read(root).is_empty());
}

#[test]
fn two_values_for_a_key_start_a_new_generation() {
    let fixture = Fixture::new("store_two_values");
    let root = fixture.root();
    add(root, &made(0..10));
    let store = open(root);
    let old = store.rows(Kind::Commits, &context());
    let (key, _) = row(4, 40);
    store.add(&old, &BTreeMap::from([(key, b"false".to_vec())]));
    let after = store.rows(Kind::Commits, &context());
    assert!(after.is_empty());
    // What is computed now is kept, in the new generation.
    store.add(&after, &made(0..10));
    let notes = store.finish().notes;
    assert_eq!(notes, ["store: 1 keys had two values; it starts anew"]);
    assert_right(&read(root));
    assert_eq!(read(root).len(), 10);
}

#[test]
fn a_merge_that_finds_two_values_empties_the_kind() {
    let fixture = Fixture::new("store_merge_two_values");
    let root = fixture.root();
    let store = open(root);
    let first = store.rows(Kind::Commits, &context());
    for number in 0..9 {
        store.add(&first, &made([number]));
    }
    store.add(&first, &BTreeMap::from([(row(4, 40).0, b"false".to_vec())]));
    let notes = store.finish().notes;
    assert_eq!(notes, ["store: 1 keys had two values; it starts anew"]);
    assert!(read(root).is_empty());
}

#[test]
fn old_and_dead_files_go_and_new_ones_stay() {
    let fixture = Fixture::new("store_old_files_go");
    let root = fixture.root();
    let folder = StoreFolder::below(root);
    add(root, &made(0..5));
    let old = files(root, "tab")[0].clone();
    add(root, &made(5..10));
    age(&old, 31 * 24 * HOUR);
    let beside = |name: &str| old.with_file_name(name);
    fs::write(beside("1-1-1.part"), "x").unwrap();
    fs::write(beside("1-1-2.part"), "x").unwrap();
    fs::write(beside("notes.txt"), "not ours").unwrap();
    age(&beside("1-1-1.part"), 2 * HOUR);
    age(&beside("notes.txt"), 99 * 24 * HOUR);
    evict::evict(&folder, u64::MAX).unwrap();
    assert!(!old.exists());
    assert!(!beside("1-1-1.part").exists());
    assert!(beside("1-1-2.part").exists());
    assert!(beside("notes.txt").exists());
    assert_eq!(read(root).len(), 5);
}

#[test]
fn a_full_store_drops_what_was_unused_for_longest() {
    let fixture = Fixture::new("store_drops_unused");
    let root = fixture.root();
    for number in 0..5 {
        let before = files(root, "tab");
        add(root, &BTreeMap::from([row(number, 10_000)]));
        let new = files(root, "tab")
            .into_iter()
            .find(|path| !before.contains(path));
        age(&new.unwrap(), HOUR * (10 - number));
    }
    // About 51,000 bytes. 80 % of 45,000 holds three tables.
    evict::evict(&StoreFolder::below(root), 45_000).unwrap();
    let rows = read(root);
    let left: Vec<u32> = (0..5)
        .filter(|&n| rows.get(&row(n, 10_000).0).is_some())
        .collect();
    assert_eq!(left, [2, 3, 4]);
}

#[test]
fn reading_a_table_makes_it_young_and_a_time_in_the_future_is_corrected() {
    let fixture = Fixture::new("store_reading_makes_young");
    let root = fixture.root();
    add(root, &made(0..5));
    let table = files(root, "tab")[0].clone();
    let is_now = || {
        let time = table.metadata().unwrap().modified().unwrap();
        let apart = SystemTime::now().duration_since(time);
        apart.is_ok_and(|apart| apart < HOUR)
    };
    age(&table, 29 * 24 * HOUR);
    assert_eq!(read(root).len(), 5);
    assert!(is_now());
    let file = fs::File::options().write(true).open(&table).unwrap();
    file.set_modified(SystemTime::now() + 9_000 * HOUR).unwrap();
    evict::evict(&StoreFolder::below(root), u64::MAX).unwrap();
    assert!(is_now(), "or it would never go");
}

#[test]
fn a_merge_leaves_outside_lists_alone() {
    let fixture = Fixture::new("store_merge_outside");
    let root = fixture.root();
    let store = open(root);
    let place = Context::new(Kind::Outside, &[b"list"]);
    let first = store.rows(Kind::Outside, &place);
    for number in 0..12 {
        store.add(&first, &made([number]));
    }
    // A list names its tables, so they must stay as they are.
    merge::merge(&StoreFolder::below(root)).unwrap();
    assert_eq!(files(root, "tab").len(), 12);
}

/// The tables of a runner with another version stand in another folder. It must find them after
/// this one read, wrote, joined, emptied and dropped its own, 40 times in turn.
#[test]
fn another_version_keeps_its_tables() {
    let fixture = Fixture::new("store_another_version");
    let root = fixture.root();
    add(root, &made(0..5));
    let own = files(root, "tab")[0].clone();
    let own_kind = root.join(".harness/store/v1/commits-1");
    let mut bytes = fs::read(&own).unwrap();
    bytes[12] = 2;
    let end = bytes.len() - 32;
    let seal = crate::sha256::digest(&bytes[..end]);
    bytes[end..].copy_from_slice(&seal);
    let inside = own.strip_prefix(&own_kind).unwrap();
    let other = root.join(".harness/store/v1/commits-2").join(inside);
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, &bytes).unwrap();
    // One lies in the wrong folder: it is not read and not deleted.
    let astray = own.with_file_name("0123456789abcdef0123456789abcdef.tab");
    fs::write(&astray, &bytes).unwrap();
    for turn in 1..=40 {
        let store = open(root);
        let rows = store.rows(Kind::Commits, &context());
        assert_right(&rows);
        store.add(&rows, &made(turn * 5..turn * 5 + 5));
        if turn == 30 {
            store.clear(Kind::Commits);
        }
        let notes = store.finish().notes;
        assert!(
            notes.iter().all(|note| note.contains("0123456789abcdef")),
            "{notes:?}"
        );
        assert_eq!(fs::read(&other).unwrap(), bytes, "turn {turn}");
        assert_eq!(astray.exists(), turn < 30);
    }
    assert_eq!(read(root).len(), 50);
}
