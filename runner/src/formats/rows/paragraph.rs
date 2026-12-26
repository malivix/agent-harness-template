//! The `Paragraph` type.

use crate::engine::answer::LineRange;

/// A paragraph or an item of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    /// Its text on one line, without marks.
    pub text: String,
    /// Its lines.
    pub lines: LineRange,
}
