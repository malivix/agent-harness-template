//! The `MdLine` type of the `markdown` module, in its own file (CODE-13).

use super::MdKind;

/// One line of a Markdown file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdLine {
    /// The 1-based line number.
    pub number: u32,
    /// What the line is.
    pub kind: MdKind,
    /// The line as written, without its line end.
    pub text: String,
}
