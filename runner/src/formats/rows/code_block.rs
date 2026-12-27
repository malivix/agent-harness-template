//! The `CodeBlock` type.

use crate::engine::answer::LineRange;

/// A block of code in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeBlock {
    /// The word after the fence.
    pub language: Option<String>,
    /// The code.
    pub text: String,
    /// Its lines, without the fences.
    pub lines: LineRange,
}
