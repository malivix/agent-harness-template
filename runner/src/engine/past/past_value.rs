//! The `PastValue` type.

use super::super::answer::Value;

/// The value of a row at an earlier commit.
#[derive(Clone, Debug, PartialEq)]
pub struct PastValue {
    /// The commit.
    pub commit: String,
    /// Its Unix time.
    pub at: i64,
    /// The value.
    pub value: Value,
}
