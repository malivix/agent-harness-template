//! The `StoreFault` type.

use std::fmt;
use std::io;

/// Why the store could not do something. The run goes on without it.
#[derive(Debug)]
pub enum StoreFault {
    /// The system refused.
    Io(io::Error),
    /// A table did not pass its checks.
    Damaged(String),
    /// A table or another thing stands where it does not belong. It is left alone.
    Astray(String),
    /// This many rows do not fit into a table.
    TooLarge(usize),
    /// This many keys had two values.
    Clash(u64),
    /// Complete snapshots with different contents have the same source and date.
    ConflictingLists,
    /// A complete answer would require more bytes than this read permits.
    ReadLimit,
    /// A row that was computed again was another one.
    False,
    /// This part is not built.
    NotBuilt,
}

impl From<io::Error> for StoreFault {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for StoreFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "store off: {error}"),
            Self::Damaged(table) => write!(f, "store: table {table} is damaged and was left out"),
            Self::Astray(name) => write!(f, "store: {name} does not belong there and was left out"),
            Self::TooLarge(rows) => write!(f, "store: {rows} rows are too large and were not kept"),
            Self::Clash(keys) => write!(f, "store: {keys} keys had two values; it starts anew"),
            Self::ReadLimit => f.write_str("store: the list of tables exceeded the read limit"),
            Self::ConflictingLists => f.write_str("store: two lists disagree for the same date"),
            Self::False => f.write_str("store: a stored row was false; it starts anew"),
            Self::NotBuilt => f.write_str("store: not built yet"),
        }
    }
}
