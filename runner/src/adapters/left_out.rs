//! The `LeftOut` type.

use serde::{Deserialize, Serialize};

/// An item that the adapter did not look at. It is a gap of its row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// The row.
    pub row: String,
    /// The item.
    pub item: String,
    /// Why.
    pub why: String,
}
