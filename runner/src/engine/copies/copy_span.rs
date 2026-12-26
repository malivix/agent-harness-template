//! The `CopySpan` type.

use super::super::answer::LineRange;
use super::super::facts::FileId;

/// One of the places of a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CopySpan {
    /// The file.
    pub file: FileId,
    /// Its lines.
    pub lines: LineRange,
    /// Its first token.
    pub token: u32,
}
