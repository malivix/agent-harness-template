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
    /// This many keys had two values.
    Clash(u64),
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
            Self::Clash(keys) => write!(f, "store: {keys} keys had two values; it starts anew"),
            Self::NotBuilt => f.write_str("store: not built yet"),
        }
    }
}
