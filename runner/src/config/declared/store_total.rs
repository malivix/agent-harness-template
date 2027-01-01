//! A pair of integer totals to compare after the test clock advances.
use serde::Deserialize;

/// One side of a declared comparison. The runner never executes this query.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TotalSource {
    /// Public label of the local test store.
    pub store: String,
    /// Read one signed integer per returned row.
    pub query: String,
}

/// A named failure point and the two reads that should still agree.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreTotal {
    /// Stable rule name.
    pub name: String,
    /// Failure point reached in the test fixture.
    pub fault: String,
    /// Time to advance before reading either store, in milliseconds.
    pub settle_ms: u32,
    /// First source.
    pub left: TotalSource,
    /// Second source.
    pub right: TotalSource,
}
