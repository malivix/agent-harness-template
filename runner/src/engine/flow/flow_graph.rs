//! The `FlowGraph` type.

use super::super::facts::{NodeIndex, RowRef};
use super::maker::Piece;
use super::{FlowBlock, FlowEdge, Write};

/// The blocks of a function. The first is the entry and the last the exit; both have no steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowGraph {
    /// The blocks.
    pub blocks: Vec<FlowBlock>,
    /// The nodes of all blocks, in the order in which they run. They are nodes of
    /// `KeptFunction::nodes`: statements, conditions, and the operators that split a condition.
    pub steps: Vec<NodeIndex>,
    /// The ways, sorted.
    pub edges: Vec<FlowEdge>,
    /// Source and destination tokens of reachable explicit jumps within
    /// the function (break, continue and goto), before any cleanup.
    pub(crate) jumps: Vec<(u32, u32)>,
    /// The function that it was made of.
    pub(in crate::engine) function: RowRef,
    /// What the blocks do with names. The steps do not say which tokens run in which block.
    pub(in crate::engine) pieces: Vec<Piece>,
    pub(in crate::engine) writes: Vec<Write>,
}
