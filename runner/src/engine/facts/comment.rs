//! The `Comment` type.

/// A comment, as bytes of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    /// The first byte, with the mark of the comment.
    pub start: u32,
    /// The byte after the last one.
    pub end: u32,
}
