//! Reduce entire structured primitives, then count the choices left.
//! NIST SP 500-235, section 10.2. A partial selection must stay intact.
use std::collections::BTreeMap;

use crate::engine::answer::{Reason, Value};
use crate::engine::{FlowGraph, Work};

type Links = BTreeMap<usize, usize>;

pub(super) fn count(graph: &FlowGraph, work: &Work) -> Result<Value, Reason> {
    let n = graph.blocks.len();
    let m = graph.edges.len() as u64;
    work.draw(8 * n as u64 + m * (12 + 4 * u64::from(n.max(1).ilog2())))?;
    let edges = graph
        .edges
        .iter()
        .map(|edge| (edge.from as usize, edge.to as usize));
    reduce(n, edges).map(Value::count)
}

fn reduce(n: usize, edges: impl Iterator<Item = (usize, usize)>) -> Result<u64, Reason> {
    let mut next = vec![Links::new(); n];
    let mut prev = vec![Links::new(); n];
    for (from, to) in edges {
        *next[from].entry(to).or_default() += 1;
        *prev[to].entry(from).or_default() += 1;
    }
    let live = reach(0, &next);
    let exits = reach(n - 1, &prev);
    let mut pending = Vec::new();
    for at in 0..n {
        if live[at] {
            if !exits[at] {
                return Err(Reason::UnknownForm);
            }
            pending.push(at);
            prev[at].retain(|p, _| live[*p]);
        } else {
            next[at].clear();
        }
    }

    // Every successful edit removes at least one edge. Only the vertices
    // touching an edited edge can become the next primitive.
    while let Some(at) = pending.pop() {
        let before = single(&prev[at]);
        if let Some(after) = single(&next[at]) {
            if let Some(p) = before {
                // A step between two edges has no choice or join.
                next[p].remove(&at);
                prev[after].remove(&at);
                next[at].clear();
                prev[at].clear();
                *next[p].entry(after).or_default() += 1;
                *prev[after].entry(p).or_default() += 1;
                pending.extend([p, after]);
            }
        } else if next[at].len() == 1 {
            // All alternatives reach one join with no branch left inside.
            if let Some((&to, _)) = next[at].first_key_value() {
                next[at].insert(to, 1);
                prev[to].insert(at, 1);
                pending.extend([at, to]);
            }
        } else if let Some(back) = loop_edge(at, before, &next) {
            next[at].remove(&back);
            prev[back].remove(&at);
            // The one remaining edge may now enter a bottom test
            // through a straight body.
            pending.extend([at, back]);
            pending.extend(next[at].keys().copied());
        }
    }
    // E - V + 2, using the single exit and omitting deleted vertices.
    let choices = next
        .iter()
        .map(|row| row.values().sum::<usize>().saturating_sub(1) as u64);
    Ok(1 + choices.sum::<u64>())
}

fn single(links: &Links) -> Option<usize> {
    let (&at, &count) = links.first_key_value()?;
    (links.len() == 1 && count == 1).then_some(at)
}

/// A loop with a single test either jumps to itself or returns to a
/// straight body. A second entry into the test rules the latter out.
fn loop_edge(at: usize, before: Option<usize>, next: &[Links]) -> Option<usize> {
    let ways = &next[at];
    if ways.len() != 2 || ways.values().any(|&count| count != 1) {
        return None;
    }
    if ways.contains_key(&at) {
        return Some(at);
    }
    let p = before?;
    (ways.contains_key(&p) && single(&next[p]) == Some(at)).then_some(p)
}

fn reach(start: usize, links: &[Links]) -> Vec<bool> {
    let mut seen = vec![false; links.len()];
    let mut pending = vec![start];
    while let Some(at) = pending.pop() {
        if !std::mem::replace(&mut seen[at], true) {
            pending.extend(links[at].keys().copied());
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::{Reason, reduce};

    #[test]
    fn nested_loops_do_not_depend_on_block_numbers() {
        for (i, j) in [(1, 2), (2, 1)] {
            let edges = [(0, i), (i, i), (i, j), (j, i), (j, 3)];
            assert_eq!(reduce(4, edges.into_iter()), Ok(1), "{edges:?}");
        }
    }

    #[test]
    fn all_arms_must_rejoin_before_a_selection_folds() {
        let edges = [
            (0, 1),
            (1, 2),
            (1, 3),
            (1, 4),
            (2, 5),
            (3, 5),
            (4, 5),
            (5, 6),
        ];
        assert_eq!(reduce(7, edges.into_iter()), Ok(1));
        let mixed = [(0, 1), (1, 2), (1, 2), (1, 3), (2, 1), (2, 3)];
        assert_eq!(reduce(4, mixed.into_iter()), Ok(4));
        let partial = [(0, 1), (1, 2), (1, 2), (1, 3), (2, 1)];
        assert_eq!(reduce(4, partial.into_iter()), Ok(3));
    }

    #[test]
    fn a_dead_cycle_is_ignored_but_a_live_closed_cycle_is_unknown() {
        let edges = [(0, 1), (1, 3), (2, 2)];
        assert_eq!(reduce(4, edges.into_iter()), Ok(1));
        assert_eq!(
            reduce(4, edges.into_iter().chain([(1, 2)])),
            Err(Reason::UnknownForm)
        );
    }
}
