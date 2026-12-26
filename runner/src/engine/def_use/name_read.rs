//! The `NameRead` type.

use super::super::facts::NameId;

/// A read of a local name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameRead {
    /// The name.
    pub name: NameId,
    /// The number of the variable in this function. Two variables can have one name.
    pub variable: u32,
    /// The block.
    pub block: u32,
    /// The token of the name in `KeptFunction::tokens`.
    pub token: u32,
    /// A function without a name reads it, so nobody knows when.
    pub is_captured: bool,
}
