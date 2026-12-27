//! The ways through a function.

mod edge_kind;
mod flow_block;
mod flow_edge;
mod flow_graph;
mod forms;
mod hidden_exits;
mod jumps;
mod layout;
mod left_out;
mod logic;
mod lower;
mod maker;
mod writes;

pub use edge_kind::EdgeKind;
pub use flow_block::FlowBlock;
pub use flow_edge::FlowEdge;
pub use flow_graph::FlowGraph;

pub(super) use layout::Layout;
use lower::lower;
pub(super) use lower::{is_bare_return, results};
pub(super) use maker::Act;
pub(super) use writes::{Write, WriteForm};

use super::Work;
use super::answer::Reason;
use super::facts::KeptFunction;

/// The blocks and edges of `function`.
///
/// A panic or an exception out of a call has an edge only below a `try` or a `with` of Python: each
/// block there leads to the handler, to `finally` or behind the `with`. Everywhere else [`FlowGraph::hidden_exits`] says which blocks
/// control can leave so.
///
/// # Errors
///
/// [`Reason::UnknownForm`] when a part of the function has a form that is not known,
/// [`Reason::WorkLimit`] or [`Reason::Deadline`]. A copy does not say whether the reader of the tree
/// left something out. [`Project::flow`](super::Project::flow) does, so units ask that.
pub fn flow(function: &KeptFunction, work: &Work) -> Result<FlowGraph, Reason> {
    lower(&Layout::new(function), work)
}

#[cfg(test)]
pub(super) mod tests;
