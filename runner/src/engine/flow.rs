//! The ways through a function.

mod edge_kind;
mod flow_block;
mod flow_edge;
mod flow_graph;

pub use edge_kind::EdgeKind;
pub use flow_block::FlowBlock;
pub use flow_edge::FlowEdge;
pub use flow_graph::FlowGraph;

use super::Work;
use super::answer::Reason;
use super::facts::KeptFunction;

/// The blocks and edges of `function`. There are no edges for panics and exceptions out of calls.
///
/// # Errors
///
/// [`Reason::UnknownForm`] when a part of the function was not read, [`Reason::WorkLimit`],
/// [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn flow(_function: &KeptFunction, _work: &Work) -> Result<FlowGraph, Reason> {
    Err(Reason::NotBuilt)
}
