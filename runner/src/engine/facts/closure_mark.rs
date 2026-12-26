//! The `ClosureMark` type.

use super::{NodeIndex, TokenSpan};

/// A function without a name, as the tree reader saw it. It gets no row of its own: its nodes
/// count for the function around it. The mark says where it ends, which its node does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosureMark {
    /// Its node.
    pub node: NodeIndex,
    /// From its first token to its last one.
    pub span: TokenSpan,
    /// The function with a name around it, in `Tree::functions`. `None` at the top of the file.
    pub function: Option<u32>,
}
