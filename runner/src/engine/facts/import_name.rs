//! The `ImportName` type.

use super::NameId;

/// One name that an import brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportName {
    /// The name in the other file. `*` for all.
    pub name: NameId,
    /// The name here. The same one, when the import gives no other.
    pub here: NameId,
}
