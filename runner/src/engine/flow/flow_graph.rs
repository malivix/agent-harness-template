//! The `FlowGraph` type.

use super::super::facts::NodeIndex;
use super::{FlowBlock, FlowEdge};

/// The blocks of a function. The first is the entry and the last the exit; both have no steps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowGraph {
    /// The blocks.
    pub blocks: Vec<FlowBlock>,
    /// The nodes of all blocks, in the order in which they run. They are nodes of
    /// `KeptFunction::nodes`: statements, conditions, and the operators that split a condition.
    pub steps: Vec<NodeIndex>,
    /// The ways, sorted.
    pub edges: Vec<FlowEdge>,
}
