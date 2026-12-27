//! The `DeclaredLimit` type.

use serde::Deserialize;

/// A number that a row must keep.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredLimit {
    /// The row.
    pub row: String,
    /// What it is about: a path, a query, a page or a service.
    pub place: String,
    /// The number.
    pub value: f64,
    /// Its unit.
    pub unit: String,
}
