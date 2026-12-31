//! Writes a new table: under another name first, then renamed.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::Path;

use super::folder::{context_folder, disk};
use super::table::{self, EMPTY, Head, LARGEST, PER_ROW};
use super::{Key, StoreFault, StoreFolder, StoredRows, generation};

/// The size that a writer aims at. Several tables of it are checked side by side.
pub(super) const TARGET: usize = 8 << 20;

/// A row by reference.
pub(super) type Row<'a> = (&'a Key, &'a [u8]);

/// Writes `rows` beside the tables that were read as `read`.
///
/// They go into the generation that was read. If a newer one exists by now, nobody reads them. If
/// none was read, they go into the newest: they are computed now, so they cannot bring back an old
/// row.
///
/// It returns how many rows are kept, and why the others are not.
pub(super) fn add(
    folder: &StoreFolder,
    read: &StoredRows,
    rows: &BTreeMap<Key, Vec<u8>>,
) -> (usize, Result<(), StoreFault>) {
    let all = rows.iter().map(|(key, value)| (key, value.as_slice()));
    let (fitting, large): (Vec<Row<'_>>, Vec<Row<'_>>) =
        all.partition(|(_, value)| value.len() <= LARGEST - EMPTY - PER_ROW);
    let mut kept = 0;
    let done = add_fitting(folder, read, &fitting, &mut kept);
    let done = done.and(if large.is_empty() {
        Ok(())
    } else {
        Err(StoreFault::TooLarge(large.len()))
    });
    (kept, done)
}

fn add_fitting(
    folder: &StoreFolder,
    read: &StoredRows,
    rows: &[Row<'_>],
    kept: &mut usize,
) -> Result<(), StoreFault> {
    let generation = match read.generation() {
        Some(name) => name.to_owned(),
        None => generation::newest(folder, read.kind())?,
    };
    let inner = context_folder(read.context());
    let name = read.kind().folder();
    let place = [name.as_str(), &generation, &inner];
    let head = Head::new(read.kind(), read.context());
    for piece in pieces(rows) {
        table(folder, &place, &table::build(&head, piece))?;
        *kept += piece.len();
    }
    Ok(())
}

/// Cuts sorted rows into tables of at most [`TARGET`]. A larger row gets a table of its own.
pub(super) fn pieces<'a, 'b>(rows: &'b [Row<'a>]) -> Vec<&'b [Row<'a>]> {
    let mut pieces = Vec::new();
    let (mut start, mut size) = (0, EMPTY);
    for (at, (_, value)) in rows.iter().enumerate() {
        let more = PER_ROW + value.len();
        if size + more > TARGET && at > start {
            pieces.push(&rows[start..at]);
            (start, size) = (at, EMPTY);
        }
        size += more;
    }
    if start < rows.len() {
        pieces.push(&rows[start..]);
    }
    pieces
}

/// Writes one table and returns its name.
pub(super) fn table(folder: &StoreFolder, place: &[&str], bytes: &[u8]) -> io::Result<String> {
    let name = table::name(bytes);
    let write = || {
        let at = folder.make(place)?;
        let target = at.join(&name);
        // The name follows from the bytes, so another run may have written the same table. A torn
        // one is replaced.
        if holds(&target, bytes) {
            return Ok(());
        }
        disk::put(&target, bytes, &at).or_else(|error| {
            // On Windows nobody can replace a file that is being read.
            if holds(&target, bytes) {
                Ok(())
            } else {
                Err(error)
            }
        })
    };
    match write() {
        // Another run removed the empty folder in between.
        Err(error) if error.kind() == ErrorKind::NotFound => write()?,
        done => done?,
    }
    Ok(name)
}

/// True when the plain file at `path` has these bytes.
pub(super) fn holds(path: &Path, bytes: &[u8]) -> bool {
    let is_same_size = |state| matches!(state, Some((size, _)) if size == bytes.len() as u64);
    disk::state(path).is_ok_and(is_same_size)
        && disk::read(path, bytes.len(), bytes.len()).is_ok_and(|found| found == bytes)
}
