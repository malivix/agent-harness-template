//! The `Item` type.

use super::{ItemKind, NameId, RowId, Visibility};
use crate::engine::answer::LineRange;

/// A declared name that other code can use: every one outside of function bodies, and each
/// function, type and module inside of them. A local variable or constant is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// Its name.
    pub name: NameId,
    /// What it is.
    pub kind: ItemKind,
    /// Who can use it.
    pub visibility: Visibility,
    /// What a user relies on, as written with single spaces. Equal numbers mean equal text, on
    /// both sides of a change.
    pub signature: NameId,
    /// The item around it, in `FileRecord::items`.
    pub owner: Option<RowId>,
    /// Its name holds only inside of the function or the object literal around it. No other code
    /// can use it.
    pub is_local: bool,
    /// Its lines.
    pub lines: LineRange,
}
