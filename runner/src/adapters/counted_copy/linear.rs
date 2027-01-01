//! Straight runs from entry or a jump target to the next jump or return.
#[cfg(test)]
mod tests;

use crate::engine::{
    EdgeKind, FlowEdge, FlowGraph, Work,
    answer::Reason,
    facts::{KeptFunction, Keyword, NodeKind, TokenKind},
};
use std::collections::{BTreeSet, HashSet};

pub(super) fn coverage(
    function: &KeptFunction,
    graph: &FlowGraph,
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<(u32, u32), Reason> {
    let n = graph.blocks.len();
    let mut positions = Vec::new();
    let mut jumps = HashSet::new();
    work.draw((n + graph.steps.len()) as u64)?;
    for (i, block) in graph
        .blocks
        .iter()
        .enumerate()
        .skip(1)
        .take(n.saturating_sub(2))
    {
        let steps = block.steps.of(&graph.steps);
        let mut first = u32::MAX;
        let mut last = 0;
        for node in steps {
            let point = function
                .nodes
                .get(node.index())
                .ok_or(Reason::UnknownForm)?;
            first = first.min(point.token);
            last = last.max(point.token);
            if matches!(
                point.kind,
                NodeKind::Break | NodeKind::Continue | NodeKind::Return | NodeKind::Throw
            ) || (function.tokens.kind[point.token as usize] == TokenKind::Keyword
                && Keyword::from_code(function.tokens.value[point.token as usize])
                    == Some(Keyword::Goto))
            {
                jumps.insert(i);
            }
        }
        if first == u32::MAX {
            return Err(Reason::UnclearLink);
        }
        positions.push((first, last, i));
    }
    positions.sort_unstable();
    if positions.windows(2).any(|p| p[0].1 >= p[1].0) {
        return Err(Reason::UnclearLink);
    }
    let order: Vec<_> = positions.iter().map(|&(_, _, i)| i).collect();
    runs(&order, &jumps, &graph.edges, calls, work)
}

#[cfg(test)]
fn triples(
    order: &[usize],
    edges: &[FlowEdge],
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<(u32, u32), Reason> {
    runs(order, &HashSet::new(), edges, calls, work)
}

fn runs(
    order: &[usize],
    jumps: &HashSet<usize>,
    edges: &[FlowEdge],
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<(u32, u32), Reason> {
    let n = order.len() + 2;
    work.draw(5 * (n + edges.len()) as u64)?;
    super::basis::dimension(n, edges)?;
    let mut entry = edges.iter().filter(|e| e.from == 0);
    let first = entry.next().ok_or(Reason::UnknownForm)?.to as usize;
    if first == n - 1 || entry.next().is_some() {
        return Err(Reason::UnclearLink);
    }
    let mut next = vec![None; n];
    for pair in order.windows(2) {
        if !jumps.contains(&pair[0]) {
            next[pair[0]] = Some(pair[1]);
        }
    }
    let mut starts = BTreeSet::from([first]);
    let mut onward = vec![None; n];
    let mut targets = vec![BTreeSet::new(); n];
    let mut ends = Vec::new();
    for edge in edges {
        let (from, to) = (edge.from as usize, edge.to as usize);
        let jump = from != 0
            && (next[from] != Some(to) || matches!(edge.kind, EdgeKind::Error | EdgeKind::Back));
        ends.push(jump);
        if jump {
            targets[from].insert(to);
            if to != n - 1 {
                starts.insert(to);
            }
        } else {
            onward[from] = Some(to);
        }
    }
    let mut possible = 0_usize;
    for start in starts {
        let mut at = Some(start);
        while let Some(block) = at {
            work.draw(1)?;
            possible += targets[block].len();
            at = onward[block];
        }
    }
    let mut seen = HashSet::new();
    for walk in calls {
        work.draw(walk.len() as u64)?;
        let mut start = first;
        for &i in walk {
            if ends[i] {
                seen.insert((start, edges[i].from, edges[i].to));
                start = edges[i].to as usize;
            }
        }
    }
    if possible == 0 {
        return Err(Reason::Undefined);
    }
    let small = |v| u32::try_from(v).map_err(|_error| Reason::TooLarge);
    Ok((small(seen.len())?, small(possible)?))
}
