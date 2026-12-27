//! A list from outside at one date: all its tables, or nothing.

mod dated;

pub use dated::Snapshot;

use std::collections::BTreeMap;

use super::{Key, StoreFault, StoreFolder};

/// The newest list of `source` whose tables are all there.
///
/// # Errors
///
/// [`StoreFault::NotBuilt`], or when the system refuses.
pub fn newest(_folder: &StoreFolder, _source: &str) -> Result<Option<Snapshot>, StoreFault> {
    Err(StoreFault::NotBuilt)
}

/// Writes a list: its tables first and then the file that names them.
///
/// # Errors
///
/// As [`newest`].
pub fn publish_snapshot(
    _folder: &StoreFolder,
    _source: &str,
    _date: &str,
    _rows: &BTreeMap<Key, Vec<u8>>,
) -> Result<(), StoreFault> {
    Err(StoreFault::NotBuilt)
}
