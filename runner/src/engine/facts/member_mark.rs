//! The `MemberMark` type.

use super::{MemberKind, TokenSpan};

/// A field or a variant, as the tree reader saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemberMark {
    /// The token of its name. For a field without a name, the first token of its type.
    pub name: u32,
    /// Its type as written, or what a variant holds.
    pub written: Option<TokenSpan>,
    /// What it is.
    pub kind: MemberKind,
}
