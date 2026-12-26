//! The `ParameterMark` type.

use super::{ParameterKind, TokenSpan};

/// A parameter, as the tree reader saw it. The parameters of a function stand together in
/// `Tree::parameters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterMark {
    /// The token of its name, or `None` for a pattern.
    pub name: Option<u32>,
    /// Its type as written.
    pub written: Option<TokenSpan>,
    /// Its role.
    pub kind: ParameterKind,
}
