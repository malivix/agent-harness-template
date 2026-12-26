//! The search for cycles.

use super::super::{Components, Grouped};

/// Not seen, or not in a finished cycle.
const NONE: u32 = u32::MAX;

/// A node whose targets are being looked at.
struct Frame {
    node: u32,
    /// Its position in the order of the visits.
    order: u32,
    /// The next target, in `Grouped::values`.
    next: u32,
    end: u32,
}

/// Tarjan's search in the form of Pearce: one number for each node is enough, because the order
/// of a node is needed only while its frame is open. It takes one step for each node and edge.
///
/// A cycle gets its number when the search leaves it, after everything that it leads to.
struct Search<'a> {
    targets: &'a Grouped<u32>,
    /// The smallest order that a node is known to reach among the open ones.
    low: Vec<u32>,
    of: Vec<u32>,
    count: u32,
    seen: u32,
    /// Seen nodes that are in no finished cycle.
    open: Vec<u32>,
    frames: Vec<Frame>,
}

/// The cycles of the graph with these targets, each of which is a node.
pub(super) fn components(targets: &Grouped<u32>) -> Components {
    let size = targets.len() as usize;
    let mut search = Search {
        targets,
        low: vec![NONE; size],
        of: vec![NONE; size],
        count: 0,
        seen: 0,
        open: Vec::new(),
        frames: Vec::new(),
    };
    for node in 0..targets.len() {
        if search.low[node as usize] == NONE {
            search.from(node);
        }
    }
    Components {
        of: search.of,
        count: search.count,
    }
}

/// The nodes of each cycle.
pub(super) fn members(cycles: &Components) -> Grouped<u32> {
    let pairs: Vec<(u32, u32)> = cycles.of.iter().copied().zip(0..).collect();
    Grouped::new(cycles.count, &pairs)
}

impl Search<'_> {
    fn from(&mut self, start: u32) {
        self.visit(start);
        while let Some(frame) = self.frames.last_mut() {
            if frame.next < frame.end {
                let target = self.targets.values()[frame.next as usize];
                frame.next += 1;
                let node = frame.node as usize;
                let low = self.low[target as usize];
                if low == NONE {
                    self.visit(target);
                } else if self.of[target as usize] == NONE {
                    self.low[node] = self.low[node].min(low);
                }
            } else {
                let (node, order) = (frame.node, frame.order);
                self.frames.pop();
                self.leave(node, order);
            }
        }
    }

    fn visit(&mut self, node: u32) {
        let rows = self.targets.rows(node);
        self.low[node as usize] = self.seen;
        self.open.push(node);
        self.frames.push(Frame {
            node,
            order: self.seen,
            next: rows.start,
            end: rows.end,
        });
        self.seen += 1;
    }

    fn leave(&mut self, node: u32, order: u32) {
        let low = self.low[node as usize];
        if low == order {
            // Nothing below reaches above `node`, so all since then is one cycle.
            while let Some(member) = self.open.pop() {
                self.of[member as usize] = self.count;
                if member == node {
                    break;
                }
            }
            self.count += 1;
        } else if let Some(above) = self.frames.last() {
            let above = above.node as usize;
            self.low[above] = self.low[above].min(low);
        }
    }
}
