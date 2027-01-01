//! A trip begins on entering the body, even when it immediately returns.
use crate::engine::{EdgeKind, FlowGraph, Work, answer::Reason, facts::KeptFunction};

#[derive(Debug)]
pub(super) struct Trips {
    pub first: u32,
    pub last: u32,
    pub seen: u8,
}

pub(super) fn coverage(
    function: &KeptFunction,
    graph: &FlowGraph,
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<Vec<Trips>, Reason> {
    let conditions = function.loop_conditions(work)?;
    work.draw((graph.steps.len() + graph.blocks.len() + graph.edges.len()) as u64)?;
    let mut at = vec![None; function.nodes.len()];
    for (i, block) in graph.blocks.iter().enumerate() {
        for n in block.steps.of(&graph.steps) {
            at[n.index()] = Some(i);
        }
    }
    let mut loops = Vec::new();
    let mut owners = vec![None; graph.blocks.len()];
    for (node, lines) in conditions {
        let header = at[node].ok_or(Reason::UnclearLink)?;
        if owners[header].replace(loops.len()).is_some() {
            return Err(Reason::UnclearLink);
        }
        loops.push(Trips {
            first: lines.first,
            last: lines.last,
            seen: 0,
        });
    }
    if loops.is_empty() {
        return Ok(loops);
    }
    let mut outcomes = vec![(0, 0); loops.len()];
    for e in &graph.edges {
        let Some(i) = owners[e.from as usize] else {
            continue;
        };
        match e.kind {
            EdgeKind::True => outcomes[i].0 += 1,
            EdgeKind::False => outcomes[i].1 += 1,
            EdgeKind::Next | EdgeKind::Back | EdgeKind::Error => return Err(Reason::UnclearLink),
        }
    }
    if outcomes.iter().any(|&v| v != (1, 1)) {
        return Err(Reason::UnclearLink);
    }
    for walk in calls {
        work.draw((walk.len() + loops.len()) as u64)?;
        let mut current = vec![None::<u8>; loops.len()];
        for &idx in walk {
            let e = graph.edges[idx];
            if let Some(i) = owners[e.from as usize] {
                let passes = current[i].as_mut().ok_or(Reason::UnclearLink)?;
                if e.kind == EdgeKind::True {
                    *passes = (*passes + 1u8).min(2);
                }
            }
            if let Some(i) = owners[e.to as usize]
                && e.kind != EdgeKind::Back
                && let Some(n) = current[i].replace(0)
            {
                loops[i].seen |= 1 << n;
            }
        }
        for (trips, passes) in loops.iter_mut().zip(current) {
            if let Some(n) = passes {
                trips.seen |= 1 << n;
            }
        }
    }
    Ok(loops)
}
