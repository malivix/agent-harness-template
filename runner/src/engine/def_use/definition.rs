//! The `Definition` type.

use super::super::facts::NameId;

/// A write of a local name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The name.
    pub name: NameId,
    /// The block.
    pub block: u32,
    /// The token of the name in `KeptFunction::tokens`. For a parameter the token of its
    /// declaration.
    pub token: u32,
    /// The value came in as a parameter.
    pub is_parameter: bool,
}
