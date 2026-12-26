//! The `ArgumentMark` type.

use super::TokenSpan;

/// An argument of a call, as the tree reader saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArgumentMark {
    /// The token of the name that the caller writes, as in `f(size=1)`.
    pub name: Option<u32>,
    /// The value, without that name.
    pub value: TokenSpan,
}
