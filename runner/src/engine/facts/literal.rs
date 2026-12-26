//! The `Literal` type.

use super::{LiteralUse, NameId, RowId};

/// A number or a text in the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Literal {
    /// As written, with its quotes. Longer than 256 bytes: cut there.
    pub text: NameId,
    /// The function around it, in `FileRecord::functions`.
    pub function: Option<RowId>,
    /// Its line.
    pub line: u32,
    /// What it is used for.
    pub usage: LiteralUse,
}
