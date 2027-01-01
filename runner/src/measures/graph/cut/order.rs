//! Weighted Eades, Lin and Smyth order. The caller supplies only edges inside
//! components. Unrelated components can interleave without altering their cuts.

use crate::engine::answer::Reason;
use crate::engine::{Grouped, Work};
use std::collections::HashMap;

#[derive(Default, Clone, Copy)]
struct Degree {
    incoming: u32,
    outgoing: u32,
    removed: bool,
}

impl Degree {
    fn excess(self) -> Option<usize> {
        self.outgoing.checked_sub(self.incoming).map(|d| d as usize)
    }
}

/// A change only adds a new entry. Older entries are checked when popped.
/// A nonempty graph has at least one nonnegative excess, since the sum is zero.
#[derive(Default)]
struct Ready {
    sinks: Vec<u32>,
    sources: Vec<u32>,
    by_excess: HashMap<usize, Vec<u32>>,
    highest: usize,
}

impl Ready {
    fn add(&mut self, node: u32, degree: Degree) {
        if degree.outgoing == 0 {
            self.sinks.push(node);
        } else if degree.incoming == 0 {
            self.sources.push(node);
        } else if let Some(key) = degree.excess() {
            self.highest = self.highest.max(key);
            self.by_excess.entry(key).or_default().push(node);
        }
    }

    fn remove(
        &mut self,
        degrees: &mut [Degree],
        links: &[(u32, u32)],
        select: fn(&mut Degree) -> &mut u32,
    ) -> Result<(), Reason> {
        for &(other, weight) in links {
            let d = &mut degrees[other as usize];
            if !d.removed {
                let n = select(d);
                *n = n.checked_sub(weight).ok_or(Reason::Undefined)?;
                self.add(other, *d);
            }
        }
        Ok(())
    }

    fn next(&mut self, degrees: &[Degree]) -> Result<u32, Reason> {
        while let Some(node) = self.sinks.pop().or_else(|| self.sources.pop()) {
            if !degrees[node as usize].removed {
                return Ok(node);
            }
        }
        loop {
            while let Some(node) = self.by_excess.get_mut(&self.highest).and_then(Vec::pop) {
                let d = degrees[node as usize];
                if !d.removed && d.excess() == Some(self.highest) {
                    return Ok(node);
                }
            }
            self.highest = self.highest.checked_sub(1).ok_or(Reason::Undefined)?;
        }
    }
}

type WeightedEdge = (u32, u32, u32);
type Neighbour = (u32, u32);

/// Each edge is removed once. Increases of the highest bucket sum to at most
/// the number of references. Sinks go at the right end, other nodes at the left.
pub(super) fn ranks(count: u32, edges: &[WeightedEdge], work: &Work) -> Result<Vec<u32>, Reason> {
    work.draw(1 + u64::from(count) * 3 + edges.len() as u64 * 6)?;
    let mut degrees = vec![Degree::default(); count as usize];
    for &(from, to, weight) in edges {
        work.draw(u64::from(weight))?;
        let source = &mut degrees[from as usize];
        source.outgoing = source
            .outgoing
            .checked_add(weight)
            .ok_or(Reason::TooLarge)?;
        let target = &mut degrees[to as usize];
        target.incoming = target
            .incoming
            .checked_add(weight)
            .ok_or(Reason::TooLarge)?;
    }
    let lists = |pair: fn(&WeightedEdge) -> (u32, Neighbour)| {
        let pairs: Vec<_> = edges.iter().map(pair).collect();
        Grouped::new(count, &pairs)
    };
    let incoming = lists(|&(from, to, w)| (to, (from, w)));
    let outgoing = lists(|&(from, to, w)| (from, (to, w)));
    let mut ready = Ready::default();
    for (node, &degree) in (0..count).zip(&degrees).rev() {
        ready.add(node, degree);
    }
    let mut order = 0..count;
    let mut rank = vec![0; count as usize];
    for _ in 0..count {
        let node = ready.next(&degrees)?;
        let own = &mut degrees[node as usize];
        own.removed = true;
        let pos = if own.outgoing == 0 {
            order.next_back()
        } else {
            order.next()
        };
        rank[node as usize] = pos.ok_or(Reason::Undefined)?;
        ready.remove(&mut degrees, incoming.of(node), |d| &mut d.outgoing)?;
        ready.remove(&mut degrees, outgoing.of(node), |d| &mut d.incoming)?;
    }
    Ok(rank)
}
