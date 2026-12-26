//! The `Function` type.

use super::{BodyKey, Counts, FunctionFlags, NameId, RowId, Rows};
use crate::engine::answer::LineRange;

/// A function with a name, as it stays for the whole run. [`NodeKind`](super::NodeKind) says which
/// functions have one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name.
    pub name: NameId,
    /// Its own row in `FileRecord::items`.
    pub item: u32,
    /// The type, module or function around it, in `FileRecord::items`.
    pub owner: Option<RowId>,
    /// From its first word to its last token.
    pub lines: LineRange,
    /// The hash of its body.
    pub body: BodyKey,
    /// Its rows in `FileRecord::parameters`.
    pub parameters: Rows,
    /// The type that it returns, as written.
    pub result: Option<NameId>,
    /// What else is known.
    pub flags: FunctionFlags,
    /// Its counts.
    pub counts: Counts,
}
