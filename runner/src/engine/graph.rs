//! The `Graph` type.

mod cut_points;
mod cycles;
mod reach;

use super::answer::Reason;
use super::{BitSet, Components, Grouped, Work};

/// Nodes with small numbers and what each leads to. Every search is a loop and no recursion, so a
/// long chain cannot use up the stack.
///
/// All targets stand in one list, node after node, so a walk over the edges reads memory in order.
#[derive(Clone, Debug)]
pub struct Graph {
    targets: Grouped<u32>,
}

impl Graph {
    /// The most nodes for [`Graph::reach_counts`], whose time grows with nodes times edges.
    pub const REACH_NODES: u32 = 50_000;

    /// A graph with `count` nodes. Repeated edges count once, and an edge to a node that is not
    /// there is dropped. An edge from a node to itself stays, and no search changes by it.
    ///
    /// It groups three times and sorts never, so it takes linear time.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] for more edges than 32 bits can count.
    pub fn from_edges(count: u32, edges: &[(u32, u32)]) -> Result<Self, Reason> {
        if u32::try_from(edges.len()).is_err() {
            return Err(Reason::TooLarge);
        }
        // Grouped by target first: then each list of a node gets its targets in rising order.
        let turned: Vec<(u32, u32)> = edges
            .iter()
            .filter(|&&(from, _)| from < count)
            .map(|&(from, to)| (to, from))
            .collect();
        let sources = Grouped::new(count, &turned);
        drop(turned);
        let targets = Grouped::new(count, &turn(&sources));
        // Equal edges are neighbours now.
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(targets.values().len());
        for node in 0..count {
            let start = pairs.len();
            for &target in targets.of(node) {
                if pairs[start..].last() != Some(&(node, target)) {
                    pairs.push((node, target));
                }
            }
        }
        let is_plain = pairs.len() == targets.values().len();
        let targets = if is_plain {
            targets
        } else {
            Grouped::new(count, &pairs)
        };
        Ok(Self { targets })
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
    /// [`Reason::WorkLimit`] or [`Reason::Deadline`].
    pub fn components(&self, work: &Work) -> Result<Components, Reason> {
        work.draw(self.size())?;
        Ok(cycles::components(&self.targets))
    }

    /// How many nodes each one reaches, without itself.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`], and [`Reason::TooLarge`] above [`Graph::REACH_NODES`].
    pub fn reach_counts(&self, work: &Work) -> Result<Vec<u32>, Reason> {
        if self.targets.len() > Self::REACH_NODES {
            return Err(Reason::TooLarge);
        }
        let cycles = self.components(work)?;
        reach::counts(&self.targets, &cycles, work)
    }

    /// All nodes that one of `starts` reaches, with `starts`. A start that is no node is dropped.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn reach_from(&self, starts: &[u32], work: &Work) -> Result<BitSet, Reason> {
        // It draws as it goes: a small search in a large graph is cheap.
        work.draw(1 + starts.len() as u64)?;
        let count = self.targets.len();
        let mut seen = BitSet::default();
        let mut open: Vec<u32> = Vec::new();
        for &start in starts.iter().filter(|&&start| start < count) {
            if seen.insert(start) {
                open.push(start);
            }
        }
        while let Some(node) = open.pop() {
            let targets = self.targets(node);
            work.draw(1 + targets.len() as u64)?;
            open.extend(targets.iter().filter(|&&target| seen.insert(target)));
        }
        Ok(seen)
    }

    /// The layer of each node: 0 leads to nothing outside of its cycle, and every other one is
    /// one above the highest that it leads to.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn layers(&self, work: &Work) -> Result<Vec<u32>, Reason> {
        let cycles = self.components(work)?;
        work.draw(self.size())?;
        let members = cycles::members(&cycles);
        let mut layers = vec![0_u32; cycles.count as usize];
        // What a cycle leads to has a smaller number, so its layer is final already.
        for own in 0..cycles.count {
            let targets = members.of(own).iter().flat_map(|&node| self.targets(node));
            let below = targets
                .map(|&target| cycles.of[target as usize])
                .filter(|&other| other != own)
                .map(|other| layers[other as usize] + 1);
            layers[own as usize] = below.max().unwrap_or(0);
        }
        let of_node = cycles.of.iter().map(|&own| layers[own as usize]);
        Ok(of_node.collect())
    }

    /// The nodes without which the graph falls into more parts, when directions do not count.
    ///
    /// # Errors
    ///
    /// As [`Graph::components`].
    pub fn articulation(&self, work: &Work) -> Result<BitSet, Reason> {
        // Each edge is seen from both ends.
        work.draw(self.size().saturating_mul(2))?;
        let sources = Grouped::new(self.targets.len(), &turn(&self.targets));
        Ok(cut_points::cut_points(&self.targets, &sources))
    }

    /// Nodes and edges: the steps of one walk. One more, so that an empty graph draws too.
    fn size(&self) -> u64 {
        1 + u64::from(self.targets.len()) + self.targets.values().len() as u64
    }
}

/// The pairs of `lists` the other way round, in the order of the lists.
fn turn(lists: &Grouped<u32>) -> Vec<(u32, u32)> {
    (0..lists.len())
        .flat_map(|number| lists.of(number).iter().map(move |&value| (value, number)))
        .collect()
}

#[cfg(test)]
mod tests;
