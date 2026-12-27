//! The `TokenGap` type.

use super::TokenSpan;
use crate::engine::answer::Reason;

/// Tokens that the tree reader did not understand. Reading goes on after them. The function
/// around them gets `FunctionFlags::UNREAD_PART` in its record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenGap {
    /// The tokens.
    pub span: TokenSpan,
    /// Why.
    pub reason: Reason,
}
