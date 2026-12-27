//! The `FlowEdge` type.

use super::EdgeKind;

/// A way from one block to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FlowEdge {
    /// The block where it starts.
    pub from: u32,
    /// The block where it ends.
    pub to: u32,
    /// When it is taken.
    pub kind: EdgeKind,
}
