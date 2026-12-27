//! The `CallMark` type.

use super::{NodeIndex, Rows};

/// A call, as the tree reader saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallMark {
    /// Its node.
    pub node: NodeIndex,
    /// The function around it, in `Tree::functions`. `None` at the top of the file.
    pub function: Option<u32>,
    /// The names of what is called, in `Tree::segments`: `a`, `b`, `c` for `a.b.c()` and
    /// `a::b.c()`. A part that is no name, such as `f()` in `f().g()`, is left out, and then
    /// `is_partial` is true.
    pub callee: Rows,
    /// A part of the callee is no name.
    pub is_partial: bool,
    /// Its rows in `Tree::arguments`.
    pub arguments: Rows,
    /// How many loops of the same function stand around it.
    pub loop_depth: u8,
    /// Its result is awaited.
    pub is_awaited: bool,
}
