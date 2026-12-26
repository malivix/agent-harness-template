//! The `FlowBlock` type.

use super::super::facts::Rows;

/// Nodes that always run one after the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlowBlock {
    /// Its rows in `FlowGraph::steps`.
    pub steps: Rows,
}
