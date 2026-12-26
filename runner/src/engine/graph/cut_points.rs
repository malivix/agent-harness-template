//! The search for nodes that hold the graph together.

use super::super::{BitSet, Grouped};

const NONE: u32 = u32::MAX;

/// A node whose neighbours are being looked at.
struct Frame {
    node: u32,
    /// The next neighbour: first the targets, then the sources.
    next: usize,
    /// Neighbours that were first seen from here. Only the start of a search counts them.
    children: u32,
}

/// The search of Hopcroft and Tarjan with a list of frames. A node is a cut when something below
/// it reaches nothing above it. The start of a search has nothing above it and is a cut when two
/// neighbours find each other only through it.
///
/// The edge back to the node before gives a low number of at most that node, which never hides a
/// cut, so it needs no exception, and neither do loops.
pub(super) fn cut_points(targets: &Grouped<u32>, sources: &Grouped<u32>) -> BitSet {
    let count = targets.len();
    let mut cuts = BitSet::with_room(count);
    let mut order = vec![NONE; count as usize];
    let mut low = vec![NONE; count as usize];
    let mut frames: Vec<Frame> = Vec::new();
    let mut seen = 0;
    for start in 0..count {
        let mut next_node = (order[start as usize] == NONE).then_some(start);
        loop {
            if let Some(node) = next_node.take() {
                (order[node as usize], low[node as usize]) = (seen, seen);
                seen += 1;
                frames.push(Frame {
                    node,
                    next: 0,
                    children: 0,
                });
            }
            let Some(frame) = frames.last_mut() else {
                break;
            };
            let node = frame.node as usize;
            let own = targets.of(frame.node);
            let neighbour = own.get(frame.next).or_else(|| {
                let after = frame.next.checked_sub(own.len())?;
                sources.of(frame.node).get(after)
            });
            if let Some(&other) = neighbour {
                frame.next += 1;
                if order[other as usize] == NONE {
                    frame.children += 1;
                    next_node = Some(other);
                } else {
                    low[node] = low[node].min(order[other as usize]);
                }
                continue;
            }
            let children = frame.children;
            frames.pop();
            if let Some(above) = frames.last() {
                let before = above.node as usize;
                low[before] = low[before].min(low[node]);
                if frames.len() > 1 && low[node] >= order[before] {
                    cuts.insert(above.node);
                }
            } else if children > 1 {
                cuts.insert(start);
            }
        }
    }
    cuts
}
