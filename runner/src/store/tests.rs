//! The store as its callers see it.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use super::{Context, Key, Kind, Store, StoreFault, StoreMode, StoredRows, StoredTable};
use crate::engine::facts::ObjectId;

fn key(byte: u8) -> Key {
    Key([byte; 32])
}

fn context() -> Context {
    Context::new(Kind::Commits, &[b"git 2.98", b"-M50%"])
}

fn table(rows: &[(u8, &str)]) -> StoredTable {
    let mut bytes = Vec::new();
    let mut places: Vec<(Key, Range<usize>)> = Vec::new();
    for (name, value) in rows {
        let start = bytes.len();
        bytes.extend_from_slice(value.as_bytes());
        places.push((key(*name), start..bytes.len()));
    }
    StoredTable {
        bytes,
        rows: places,
    }
}

fn joined(tables: Vec<StoredTable>) -> StoredRows {
    StoredRows::new(Kind::Commits, context(), "g1".to_owned(), tables)
}

#[test]
fn rows_of_all_tables_are_found() {
    let rows = joined(vec![
        table(&[(3, "c"), (5, "")]),
        table(&[(1, "a"), (3, "c")]),
    ]);
    assert_eq!(rows.get(&key(1)), Some(&b"a"[..]));
    assert_eq!(rows.get(&key(3)), Some(&b"c"[..]));
    assert_eq!(rows.get(&key(5)), Some(&b""[..]));
    assert_eq!(rows.get(&key(4)), None);
    assert_eq!((rows.len(), rows.clashes()), (3, 0));
    let keys: Vec<Key> = rows.iter().map(|(name, _)| *name).collect();
    assert_eq!(keys, [key(1), key(3), key(5)]);
}

#[test]
fn a_key_with_two_values_has_none() {
    let first = table(&[(1, "a"), (2, "x")]);
    let rows = joined(vec![first, table(&[(2, "y")]), table(&[(2, "x")])]);
    assert_eq!(rows.get(&key(2)), None);
    assert_eq!((rows.len(), rows.clashes()), (1, 1));
}

#[test]
fn a_row_outside_of_its_table_is_dropped() {
    let mut damaged = table(&[(1, "a")]);
    damaged.rows.push((key(2), 0..9));
    let rows = joined(vec![damaged]);
    assert_eq!((rows.get(&key(2)), rows.len()), (None, 1));
}

#[test]
fn a_context_depends_on_each_part_and_its_length() {
    let of = |parts: &[&[u8]]| Context::new(Kind::Commits, parts);
    assert_eq!(of(&[b"ab", b"c"]), of(&[b"ab", b"c"]));
    assert_ne!(of(&[b"ab", b"c"]), of(&[b"a", b"bc"]));
    assert_ne!(of(&[b"a"]), of(&[b"a", b""]));
    assert_ne!(of(&[b"a"]), Context::new(Kind::Outside, &[b"a"]));
    let commit = ObjectId::parse(&"0a".repeat(20)).unwrap();
    assert_eq!(Key::of_commit(&commit).0[19..21], [10, 0]);
}

#[test]
fn a_store_that_is_off_or_broken_gives_no_rows() {
    let rows = BTreeMap::from([(key(1), vec![1])]);
    for mode in [StoreMode::Off, StoreMode::On { max_bytes: 1 }] {
        let store = Store::open(Path::new("no-such-folder"), mode);
        let read = store.rows(Kind::Commits, &context());
        assert!(read.is_empty());
        store.add(&read, &rows);
        store.clear(Kind::Commits);
        let report = store.finish();
        assert_eq!(report.added, 0);
        assert_eq!(report.notes.is_empty(), mode == StoreMode::Off);
    }
}

#[test]
fn a_damaged_table_costs_only_its_own_rows() {
    let store = || Store::open(Path::new("no-such-folder"), StoreMode::On { max_bytes: 1 });
    let faults = ["t1", "t2"].map(|name| StoreFault::Damaged(name.to_owned()));
    let sound = store();
    let rows = sound.accept(joined(vec![table(&[(1, "a")])]), &faults);
    assert_eq!(rows.get(&key(1)), Some(&b"a"[..]));
    let notes = sound.finish().notes;
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].contains("t2"));
    // A clash is no damage of one table: then nothing can be trusted.
    let two = vec![table(&[(1, "a"), (2, "x")]), table(&[(2, "y")])];
    assert!(store().accept(joined(two), &[]).is_empty());
}

mod damage;
mod faults;
mod life;
mod races;
pub(super) mod steps;
