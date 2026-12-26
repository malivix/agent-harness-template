//! The `TokenSpan` type.

/// Tokens of one file, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TokenSpan {
    /// The first token.
    pub first: u32,
    /// The last token. Not before `first`.
    pub last: u32,
}
