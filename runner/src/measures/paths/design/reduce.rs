//! Design reduction (NIST SP 500-235, section 7.4). Keep call sites,
//! including a repeated call in the test at the top of a loop.
use crate::engine::answer::Reason;
use crate::engine::{FlowGraph, Work};
use std::collections::BTreeSet;

type Links = BTreeSet<usize>;

pub(super) fn complexity(graph: &FlowGraph, calls: &[bool], work: &Work) -> Result<u64, Reason> {
    let n = graph.blocks.len();
    let m = graph.edges.len() as u64;
    work.draw(n as u64 * 8 + m * (12 + 4 * u64::from(n.max(1).ilog2())))?;
    let mut next = vec![Links::new(); n];
    let mut prev = vec![Links::new(); n];
    for edge in &graph.edges {
        let (a, b) = (edge.from as usize, edge.to as usize);
        next[a].insert(b);
        prev[b].insert(a);
    }
    let live = reach(0, &next);
    let ends = reach(n - 1, &prev);
    let mut pending = Vec::new();
    for at in 0..n {
        if live[at] {
            if !ends[at] {
                return Err(Reason::UnknownForm);
            }
            pending.push(at);
            prev[at].retain(|&p| live[p]);
        } else {
            next[at].clear();
        }
    }
    if !pending.iter().any(|&v| calls[v]) {
        return Ok(1);
    }
    let mut reduced = Reduction { next, prev, calls };
    reduced.simplify(pending);
    reduced.shortcuts(work)?;
    Ok(1 + reduced
        .next
        .iter()
        .map(|ways| ways.len().saturating_sub(1) as u64)
        .sum::<u64>())
}

struct Reduction<'a> {
    next: Vec<Links>,
    prev: Vec<Links>,
    calls: &'a [bool],
}

impl Reduction<'_> {
    fn remove(&mut self, a: usize, b: usize) {
        self.next[a].remove(&b);
        self.prev[b].remove(&a);
    }

    // Ordered sets coalesce parallel arms as soon as the last intervening
    // step disappears. Each local edit removes at least one edge.
    fn simplify(&mut self, mut pending: Vec<usize>) {
        while let Some(at) = pending.pop() {
            if self.calls[at] {
                continue;
            }
            if self.next[at].contains(&at) {
                self.remove(at, at);
            }
            if self.prev[at].len() == 1
                && self.next[at].len() == 1
                && let (Some(&from), Some(&to)) = (self.prev[at].first(), self.next[at].first())
            {
                self.remove(from, at);
                self.remove(at, to);
                self.next[from].insert(to);
                self.prev[to].insert(from);
                pending.extend([from, to]);
            }
        }
    }

    // A branch around a longer route with no intervening call adds no
    // choice. A loop may also have such a route back. Retain all paths
    // to and from the endpoints when choosing which edge can disappear.
    fn shortcuts(&mut self, work: &Work) -> Result<(), Reason> {
        let mut search = Search::new(self.next.len(), work);
        loop {
            let mut changed = false;
            work.draw(self.next.len() as u64)?;
            for a in 0..self.next.len() {
                if self.next[a].len() < 2 {
                    continue;
                }
                work.draw(self.next[a].len() as u64)?;
                let choices: Vec<_> = self.next[a].iter().copied().collect();
                for b in choices {
                    changed |= self.shortcut(a, b, &mut search)?;
                }
            }
            if !changed {
                return Ok(());
            }
        }
    }

    fn shortcut(&mut self, a: usize, b: usize, search: &mut Search<'_>) -> Result<bool, Reason> {
        if a == b || self.prev[b].len() < 2 || self.next[a].len() < 2 || !self.next[a].contains(&b)
        {
            return Ok(false);
        }
        self.remove(a, b);
        let can_drop = search.path(self, a, b, Route::Plain)?
            || (!self.calls[a]
                && !self.calls[b]
                && search.path(self, b, a, Route::Plain)?
                && search.path(self, 0, b, Route::Any)?
                && search.path(self, a, self.next.len() - 1, Route::Any)?);
        if can_drop {
            self.simplify(vec![a, b]);
        } else {
            self.next[a].insert(b);
            self.prev[b].insert(a);
        }
        Ok(can_drop)
    }
}
#[derive(Clone, Copy)]
enum Route {
    Plain,
    Any,
}
struct Search<'a> {
    work: &'a Work,
    seen: Vec<u64>,
    round: u64,
    pending: Vec<usize>,
}
impl<'a> Search<'a> {
    fn new(n: usize, work: &'a Work) -> Self {
        Self {
            work,
            seen: vec![0; n],
            round: 0,
            pending: Vec::new(),
        }
    }
    fn path(
        &mut self,
        graph: &Reduction<'_>,
        from: usize,
        to: usize,
        route: Route,
    ) -> Result<bool, Reason> {
        self.round += 1;
        self.pending.clear();
        self.pending.push(from);
        self.seen[from] = self.round;
        while let Some(at) = self.pending.pop() {
            self.work.draw(1 + graph.next[at].len() as u64)?;
            for &next in &graph.next[at] {
                if next == to {
                    return Ok(true);
                }
                if self.seen[next] != self.round
                    && !(matches!(route, Route::Plain) && graph.calls[next])
                {
                    self.seen[next] = self.round;
                    self.pending.push(next);
                }
            }
        }
        Ok(false)
    }
}

fn reach(start: usize, links: &[Links]) -> Vec<bool> {
    let mut seen = vec![false; links.len()];
    let mut pending = vec![start];
    while let Some(at) = pending.pop() {
        if !std::mem::replace(&mut seen[at], true) {
            pending.extend(links[at].iter().copied());
        }
    }
    seen
}
