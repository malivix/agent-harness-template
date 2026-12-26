//! The `LineCounts` type.

/// The lines of a file. A line with code and a comment counts for both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineCounts {
    /// All lines. A last line without a line end counts.
    pub all: u32,
    /// Lines with a token.
    pub code: u32,
    /// Lines with a comment.
    pub comment: u32,
    /// Lines with neither.
    pub blank: u32,
}
