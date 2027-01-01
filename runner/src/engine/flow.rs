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

impl KeptFunction {
    /// Condition node and source extent for each pre-tested loop whose
    /// condition is one decision. Other shapes need more than a header visit.
    pub(crate) fn loop_conditions(
        &self,
        work: &Work,
    ) -> Result<Vec<(usize, super::answer::LineRange)>, Reason> {
        use super::facts::{Node, NodeKind, TokenKind};
        work.draw((self.nodes.len() + self.tokens.len()) as u64 * 4)?;
        let layout = Layout::new(self);
        let mut result = Vec::new();
        let line =
            |i: u32| self.first_line - 1 + self.tokens.line_of(self.tokens.start[i as usize]);
        for (i, node) in self.nodes.iter().enumerate() {
            if node.kind != NodeKind::Loop {
                continue;
            }
            if node.has(Node::ENDLESS | Node::AFTER) {
                return Err(Reason::UnclearLink);
            }
            let condition = layout
                .children(i)
                .find(|&j| self.nodes[j].kind == NodeKind::Condition)
                .ok_or(Reason::UnclearLink)?;
            let test = self.nodes[condition];
            let each = writes::is_each(&layout, test.token);
            let binding = each
                && test.size == 1
                && matches!(
                    self.nodes[condition + 1].kind,
                    NodeKind::Assign | NodeKind::Define
                );
            if (test.size != 0 && !binding)
                || layout.children(i).any(|j| {
                    self.nodes[j].has(Node::UPDATE) && self.nodes[j].kind == NodeKind::Statement
                })
            {
                return Err(Reason::UnclearLink);
            }
            // Do not demand that a fixed, nonempty literal can be empty.
            if each {
                let body = layout
                    .children(i)
                    .find(|&j| self.nodes[j].kind == NodeKind::Block)
                    .ok_or(Reason::UnclearLink)?;
                let start = self.nodes[body].token;
                if start <= test.token || self.tokens.kind[(start - 1) as usize] != TokenKind::Name
                {
                    return Err(Reason::UnclearLink);
                }
            }
            let mut end = layout.end(i);
            while end > node.token
                && matches!(
                    self.tokens.kind[(end - 1) as usize],
                    TokenKind::LineEnd | TokenKind::Dedent | TokenKind::End
                )
            {
                work.draw(1)?;
                end -= 1;
            }
            if end <= node.token {
                return Err(Reason::UnclearLink);
            }
            result.push((
                condition,
                super::answer::LineRange {
                    first: line(node.token),
                    last: line(end - 1),
                },
            ));
        }
        Ok(result)
    }
}
