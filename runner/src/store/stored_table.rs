//! The `StoredTable` type.

use std::ops::Range;

use super::Key;

/// A table that was read and passed its checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredTable {
    /// All its bytes.
    pub bytes: Vec<u8>,
    /// Its keys and where each row stands in `bytes`.
    pub rows: Vec<(Key, Range<usize>)>,
}
