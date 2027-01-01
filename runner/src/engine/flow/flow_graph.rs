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

impl FlowGraph {
    /// The block that evaluates each token, where flow recorded one.
    pub(crate) fn token_blocks(
        &self,
        count: usize,
        work: &crate::engine::Work,
    ) -> Result<Vec<Option<u32>>, crate::engine::answer::Reason> {
        use super::Act;
        use crate::engine::answer::Reason;
        work.draw((count + self.pieces.len()) as u64)?;
        let mut blocks = vec![None; count];
        for piece in &self.pieces {
            let Act::Tokens(first, last) = piece.act else {
                continue;
            };
            work.draw(u64::from(last - first))?;
            let slice = blocks
                .get_mut(first as usize..last as usize)
                .ok_or(Reason::UnknownForm)?;
            for token in slice {
                if token
                    .replace(piece.block)
                    .is_some_and(|old| old != piece.block)
                {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        Ok(blocks)
    }
}
