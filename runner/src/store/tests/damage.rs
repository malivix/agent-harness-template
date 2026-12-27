//! Damaged tables: cut, changed, and wrong behind a right seal. None may give a wrong row.

use std::fs;
use std::path::Path;

use super::super::table::{self, Flaw, load};
use super::super::{Kind, StoreFault, StoreFolder, StoredRows};
use super::context;
use super::life::{add, assert_right, files, made, open, rounds, row};
use crate::fixture::{Fixture, Random};

fn loaded(root: &Path) -> (StoredRows, Vec<StoreFault>) {
    load(&StoreFolder::below(root), Kind::Commits, &context())
}

fn sealed(mut bytes: Vec<u8>) -> Vec<u8> {
    let end = bytes.len() - 32;
    let seal = crate::sha256::digest(&bytes[..end]);
    bytes[end..].copy_from_slice(&seal);
    bytes
}

/// Puts `bytes` in the place of the only table and asserts that no row comes out.
fn refuse(table: &Path, root: &Path, bytes: &[u8], what: &str) -> Vec<StoreFault> {
    fs::write(table, bytes).unwrap();
    let (rows, faults) = loaded(root);
    assert!(rows.is_empty(), "{what}");
    assert_eq!(faults.len(), 1, "{what}: {faults:?}");
    faults
}

#[test]
fn a_cut_at_every_byte_and_a_flipped_bit_in_every_byte_are_found() {
    let fixture = Fixture::new("store_cut_and_flipped");
    let root = fixture.root();
    add(root, &made(0..4));
    let table = files(root, "tab")[0].clone();
    let bytes = fs::read(&table).unwrap();
    for length in 0..bytes.len() {
        refuse(&table, root, &bytes[..length], &format!("cut at {length}"));
        assert!(!table.exists(), "a torn table is removed");
        let mut changed = bytes.clone();
        changed[length] ^= 1 << (length % 8);
        refuse(&table, root, &changed, &format!("a bit of {length}"));
    }
    refuse(&table, root, &[&bytes[..], &[0]].concat(), "a byte more");
    fs::write(&table, &bytes).unwrap();
    assert_right(&loaded(root).0);
    assert_eq!(loaded(root).0.len(), 4);
}

/// On the bytes alone: the file system would only make it slow.
#[test]
fn random_damage_of_a_large_table_is_found() {
    let fixture = Fixture::new("store_random_damage");
    add(fixture.root(), &made(0..20));
    let bytes = fs::read(&files(fixture.root(), "tab")[0]).unwrap();
    let mut random = Random::new(7);
    let size = u32::try_from(bytes.len()).unwrap();
    let mut changed = bytes.clone();
    for turn in 0..rounds(10_000) {
        let at = random.below(size) as usize;
        if turn % 4 == 0 {
            assert_eq!(table::check(bytes[..at].to_vec()), Err(Flaw::Torn));
            continue;
        }
        let mask = u8::try_from(1 + random.below(255)).unwrap();
        changed[at] ^= mask;
        assert_eq!(table::check(changed.clone()), Err(Flaw::Torn), "{at}");
        changed[at] ^= mask;
    }
    assert_eq!(
        table::check(changed).map(|(_, table)| table.rows.len()),
        Ok(20)
    );
}

/// Whoever made the seal can be wrong too. Each number of the head and each offset gets values
/// that point elsewhere.
#[test]
fn a_right_seal_over_wrong_numbers_gives_no_row() {
    let fixture = Fixture::new("store_right_seal");
    let root = fixture.root();
    add(root, &made(0..4));
    let table = files(root, "tab")[0].clone();
    let bytes = fs::read(&table).unwrap();
    let size = bytes.len() as u64;
    let offsets = 64 + 4 * 32;
    let words = [16, 24]
        .into_iter()
        .chain((offsets..offsets + 40).step_by(8));
    for at in words {
        let old = u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let near = [old.wrapping_sub(1), old + 1, old + 8, old ^ (1 << 32)];
        for value in near
            .into_iter()
            .chain([0, 3, size, size + 1, u64::MAX, 1 << 63])
        {
            let mut changed = bytes.clone();
            changed[at..at + 8].copy_from_slice(&value.to_le_bytes());
            // An inner offset that still rises only moves the border of two rows.
            let inner = (offsets + 8..offsets + 32).contains(&at) && near[..3].contains(&value);
            if value != old && !inner {
                refuse(&table, root, &sealed(changed), &format!("{value} at {at}"));
                assert!(table.exists(), "its seal is right, so it stays");
            }
        }
    }
    let mut turned = bytes.clone();
    turned[64..128].rotate_left(32);
    refuse(&table, root, &sealed(turned), "keys that fall");
    let mut twice = bytes.clone();
    twice.copy_within(64..96, 96);
    refuse(&table, root, &sealed(twice), "a key twice");
    for at in [0, 8, 12, 28, 32, 63] {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        refuse(&table, root, &sealed(changed), &format!("head byte {at}"));
    }
    for length in [0, 1, 31, 32, 72, 103] {
        let short = [&bytes[..length], &[0; 32]].concat();
        refuse(&table, root, &sealed(short), &format!("{length} bytes"));
        fs::write(&table, &bytes).unwrap();
    }
}

#[test]
fn a_damaged_table_costs_its_own_rows_and_is_named_once() {
    let fixture = Fixture::new("store_damaged_table");
    let root = fixture.root();
    add(root, &made(0..5));
    let first = files(root, "tab")[0].clone();
    add(root, &made(5..11));
    let mut bytes = fs::read(&first).unwrap();
    bytes[70] ^= 4;
    fs::write(&first, &bytes).unwrap();
    let store = open(root);
    let rows = store.rows(Kind::Commits, &context());
    assert_right(&rows);
    assert_eq!(rows.len(), 6);
    assert!(rows.get(&row(7, 40).0).is_some());
    let notes = store.finish().notes;
    let name = first.file_name().unwrap().to_str().unwrap();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains(name), "{notes:?}");
    assert!(!first.exists());
    add(root, &made(0..5));
    assert_eq!(loaded(root).0.len(), 11);
}

#[test]
fn a_file_above_the_limit_is_not_read() {
    let fixture = Fixture::new("store_file_above_limit");
    let root = fixture.root();
    add(root, &made(0..5));
    let large = files(root, "tab")[0].with_file_name("large.tab");
    // A file with a hole takes no room on the disk.
    fs::File::create(&large).unwrap().set_len(1 << 40).unwrap();
    let (rows, faults) = loaded(root);
    assert_eq!((rows.len(), faults.len()), (5, 1));
    assert!(large.exists());
}
