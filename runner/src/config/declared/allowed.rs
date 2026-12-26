//! The `Allowed` type.

use serde::Deserialize;

/// A finding that the owner accepts.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allowed {
    /// The row.
    pub row: String,
    /// The path or the name.
    pub place: String,
    /// Why.
    pub reason: String,
    /// The date on which it ends, `YYYY-MM-DD`.
    pub until: Option<String>,
}
