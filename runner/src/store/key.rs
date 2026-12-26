//! The `Key` and `Context` types.

mod context;

pub use context::Context;

use crate::engine::facts::ObjectId;

/// The name of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub [u8; 32]);

impl Key {
    /// The key of a commit: its ID, with zeros at the end.
    #[must_use]
    pub fn of_commit(commit: &ObjectId) -> Self {
        Self(commit.padded())
    }

    /// The key of a name in an outside list.
    #[must_use]
    pub fn of_name(name: &str) -> Self {
        Self(crate::sha256::digest(name.as_bytes()))
    }
}
