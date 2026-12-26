//! The `TextGap` type.

use crate::engine::answer::Reason;

/// Bytes that the lexer did not know. Reading goes on after them. Tokens, comments, gaps and the
/// spaces between them give the file back byte for byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextGap {
    /// The first byte.
    pub start: u32,
    /// The byte after the last one.
    pub end: u32,
    /// Why.
    pub reason: Reason,
}
