//! The `FunctionMark` type.

use super::{FunctionFlags, NodeIndex, Rows, TokenSpan};

/// A function as the tree reader saw it. Places are tokens of this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionMark {
    /// Its node. A closure has a [`ClosureMark`](super::ClosureMark) and no row here.
    pub node: NodeIndex,
    /// The token of its name.
    pub name: u32,
    /// From its first word, without attributes and comments, to its last token.
    pub span: TokenSpan,
    /// The type, module or function around it, in `Tree::items`.
    pub owner: Option<u32>,
    /// Its own row in `Tree::items`. A function inside a function has one too, a local one.
    pub item: u32,
    /// Its rows in `Tree::parameters`.
    pub parameters: Rows,
    /// The type that it returns, as written.
    pub result: Option<TokenSpan>,
    /// What else is known.
    pub flags: FunctionFlags,
}
