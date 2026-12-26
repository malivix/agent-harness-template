//! Writes a new table: under another name first, then renamed.

use std::collections::BTreeMap;

use super::{Key, StoreFault, StoreFolder, StoredRows};

/// Writes `rows` beside the tables that were read as `read`.
pub(super) fn add(
    _folder: &StoreFolder,
    _read: &StoredRows,
    _rows: &BTreeMap<Key, Vec<u8>>,
) -> Result<(), StoreFault> {
    Err(StoreFault::NotBuilt)
}
