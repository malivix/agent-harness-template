//! The `LiteralMark` type.

use super::LiteralUse;

/// A number or a text, as the tree reader saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiteralMark {
    /// Its token.
    pub token: u32,
    /// The function around it, in `Tree::functions`. `None` at the top of the file.
    pub function: Option<u32>,
    /// What it is used for.
    pub usage: LiteralUse,
}
