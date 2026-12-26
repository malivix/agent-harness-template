//! The `Call` type.

use super::{RowId, Rows};

/// A call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// The function around it, in `FileRecord::functions`.
    pub function: Option<RowId>,
    /// The names of what is called, in `FileRecord::callee_names`. See `CallMark::callee`.
    pub callee: Rows,
    /// Its rows in `FileRecord::arguments`.
    pub arguments: Rows,
    /// Its line.
    pub line: u32,
    /// How many loops of the same function stand around it.
    pub loop_depth: u8,
    /// A part of the callee is no name.
    pub is_partial: bool,
    /// Its result is awaited.
    pub is_awaited: bool,
}
