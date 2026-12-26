//! The `Graph` type.

use super::answer::Reason;
use super::{BitSet, Components, Grouped, Work};

/// Nodes with small numbers and what each leads to. Every search is a loop and no recursion, so a
/// long chain cannot use up the stack.
#[derive(Clone, Debug)]
pub struct Graph {
    targets: Grouped<u32>,
}

impl Graph {
    /// A graph with `count` nodes. Repeated edges count once, and an edge to a node that is not
    /// there is dropped.
    ///
    /// # Errors
    ///
    /// [`Reason::NotBuilt`].
    pub fn from_edges(_count: u32, _edges: &[(u32, u32)]) -> Result<Self, Reason> {
        Err(Reason::NotBuilt)
    }

    /// What a node leads to, rising.
    #[must_use]
    pub fn targets(&self, node: u32) -> &[u32] {
        self.targets.of(node)
    }

    /// The cycles.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
    pub fn components(&self, work: &Work) -> Result<Components, Reason> {
        work.draw(u64::from(self.targets.len()))?;
        Err(Reason::NotBuilt)
    }

    /// How many nodes each one reaches, without itself.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`], and [`Reason::TooLarge`] above 50,000 nodes.
    pub fn reach_counts(&self, work: &Work) -> Result<Vec<u32>, Reason> {
        work.draw(u64::from(self.targets.len()))?;
        Err(Reason::NotBuilt)
    }

    /// All nodes that one of `starts` reaches, with `starts`.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn reach_from(&self, _starts: &[u32], work: &Work) -> Result<BitSet, Reason> {
        work.draw(u64::from(self.targets.len()))?;
        Err(Reason::NotBuilt)
    }

    /// The layer of each node: 0 leads to nothing outside of its cycle, and every other one is
    /// one above the highest that it leads to.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn layers(&self, work: &Work) -> Result<Vec<u32>, Reason> {
        work.draw(u64::from(self.targets.len()))?;
        Err(Reason::NotBuilt)
    }

    /// The nodes without which the graph falls into more parts, when directions do not count.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn articulation(&self, work: &Work) -> Result<BitSet, Reason> {
        work.draw(u64::from(self.targets.len()))?;
        Err(Reason::NotBuilt)
    }
}
