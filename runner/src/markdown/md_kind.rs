//! The `MdKind` type of the `markdown` module, in its own file (CODE-13).

/// What a Markdown line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdKind {
    /// A heading, with its level from 1 to 6.
    Heading(u8),
    /// Text outside code and tables, list items and quotes included.
    Prose,
    /// A line inside a fenced code block, or a fence line.
    Code,
    /// A table row.
    Table,
    /// An empty line, or one of spaces only.
    Blank,
}
