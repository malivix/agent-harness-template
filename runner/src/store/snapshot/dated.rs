//! The `Snapshot` type.

use super::super::StoredRows;

/// A list from outside at one date.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Where it comes from.
    pub source: String,
    /// Its date, `YYYY-MM-DD`. It is printed with each row that uses the list.
    pub date: String,
    /// Its rows, by [`Key::of_name`](super::super::Key::of_name).
    pub rows: StoredRows,
}
