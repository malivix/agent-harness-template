//! The `FieldUse` type.

use super::{Access, NameId, RowId};

/// A use of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldUse {
    /// The function around it, in `FileRecord::functions`.
    pub function: Option<RowId>,
    /// What stands before the dot, as written.
    pub receiver: NameId,
    /// The field.
    pub field: NameId,
    /// Read or written.
    pub access: Access,
    /// Its line.
    pub line: u32,
}
