//! Basic blocks of reachable code. The name solver cuts straight lines
//! after writes so each read can use the reaching set at its own entry.
use crate::engine::answer::Reason;
use crate::engine::{EdgeKind, FlowGraph, Work};

pub(super) struct Blocks {
    pub(super) group: Vec<Option<usize>>,
    pub(super) edges: u64,
}

pub(super) fn blocks(flow: &FlowGraph, work: &Work) -> Result<Blocks, Reason> {
    let n = flow.blocks.len();
    work.draw(6 * n as u64 + 5 * flow.edges.len() as u64)?;
    let mut next = vec![Vec::new(); n];
    for edge in &flow.edges {
        next[edge.from as usize].push((edge.to as usize, edge.kind));
    }
    let mut incoming = vec![0; n];
    let mut live = vec![false; n];
    let mut stack = vec![0];
    let mut edges = 0;
    while let Some(at) = stack.pop() {
        if std::mem::replace(&mut live[at], true) {
            continue;
        }
        for &(to, _) in &next[at] {
            incoming[to] += 1;
            edges += 1;
            stack.push(to);
        }
    }

    // Keep the synthetic entry (parameter writes) and exit separate.
    let mut tail = vec![None; n];
    let mut start = live.clone();
    for (from, targets) in next.iter().enumerate().skip(1) {
        if let &[(to, EdgeKind::Next)] = targets.as_slice()
            && to != n - 1
            && incoming[to] == 1
            && live[from]
        {
            tail[from] = Some(to);
            start[to] = false;
            edges -= 1;
        }
    }
    let mut group = vec![None; n];
    for (first, begins) in start.into_iter().enumerate() {
        if !begins {
            continue;
        }
        let mut current = Some(first);
        while let Some(at) = current {
            group[at] = Some(first);
            current = tail[at];
        }
    }
    Ok(Blocks { group, edges })
}
