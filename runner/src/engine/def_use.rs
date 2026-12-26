//! Which written value reaches which read.

mod definition;
mod name_read;

pub use definition::Definition;
pub use name_read::NameRead;

use super::answer::Reason;
use super::facts::KeptFunction;
use super::{BitSet, FlowGraph, Work};

/// Where names of a function are written and read.
///
/// The definitions that reach a block are one bit set for each block and never a list of pairs:
/// 2,000 flat `if` would give 4 million pairs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefUse {
    /// The writes, sorted by block and then in the order in which they run. Parameters are
    /// written in the entry.
    pub definitions: Vec<Definition>,
    /// The reads, in the same order.
    pub reads: Vec<NameRead>,
    /// For each block the definitions that reach its start, as positions in `definitions`.
    pub reaching: Vec<BitSet>,
}

/// Finds the writes and reads of `function` and what reaches what.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn def_use(
    _flow: &FlowGraph,
    _function: &KeptFunction,
    _work: &Work,
) -> Result<DefUse, Reason> {
    Err(Reason::NotBuilt)
}

impl DefUse {
    /// The definitions that the read at this position of `reads` can see.
    ///
    /// # Errors
    ///
    /// As [`def_use`].
    pub fn definitions_of(&self, _read: usize, work: &Work) -> Result<Vec<u32>, Reason> {
        work.draw(self.definitions.len() as u64)?;
        Err(Reason::NotBuilt)
    }
}
