//! Credit a local write only up to the next assignment to that variable.
use crate::engine::{DefUse, FlowGraph, Work, answer::Reason, facts::KeptFunction};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
struct Block {
    parents: Vec<usize>,
    reads: Vec<(usize, u32)>,
    writes: BTreeMap<u32, usize>,
}

fn index(graph: &FlowGraph, uses: &DefUse, work: &Work) -> Result<Vec<Block>, Reason> {
    work.draw(
        (graph.blocks.len() + graph.edges.len() + uses.reads.len() + uses.definitions.len()) as u64,
    )?;
    let mut blocks: Vec<_> = (0..graph.blocks.len()).map(|_| Block::default()).collect();
    for edge in &graph.edges {
        blocks[edge.to as usize].parents.push(edge.from as usize);
    }
    for (i, d) in uses.definitions.iter().enumerate() {
        if blocks[d.block as usize]
            .writes
            .insert(d.variable, i)
            .is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    for (i, r) in uses.reads.iter().enumerate() {
        blocks[r.block as usize].reads.push((i, r.variable));
    }
    Ok(blocks)
}

// A write at the read itself can supply a value next time around a loop.
// Walking backwards stops at the first write, including a return to the start.
fn cyclic(blocks: &[Block], end: usize, var: u32, work: &Work) -> Result<u32, Reason> {
    work.draw(blocks.len() as u64)?;
    let mut active = vec![false; blocks.len()];
    let mut stack = vec![(end, 0)];
    let mut count = 0u32;
    active[end] = true;
    while let Some((at, next)) = stack.last_mut() {
        work.draw(1)?;
        let Some(&parent) = blocks[*at].parents.get(*next) else {
            active[*at] = false;
            stack.pop();
            continue;
        };
        *next += 1;
        if blocks[parent].writes.contains_key(&var) {
            count = count.checked_add(1).ok_or(Reason::TooLarge)?;
        } else if !active[parent] {
            active[parent] = true;
            stack.push((parent, 0));
        }
    }
    Ok(count)
}

// Sum only ancestors of this read. A write starts a new path even if
// there are many ways to reach the assignment.
fn forward(blocks: &[Block], end: usize, var: u32, work: &Work) -> Result<u32, Reason> {
    work.draw(1 + end as u64)?;
    let mut ways = vec![0u32; end + 1];
    let mut result = 0u32;
    ways[end] = 1;
    for i in (0..=end).rev() {
        let n = ways[i];
        if n == 0 {
            continue;
        }
        work.draw(blocks[i].parents.len() as u64)?;
        for &parent in &blocks[i].parents {
            let target = if blocks[parent].writes.contains_key(&var) {
                &mut result
            } else {
                &mut ways[parent]
            };
            *target = target.checked_add(n).ok_or(Reason::TooLarge)?;
        }
    }
    Ok(result)
}

fn possible(blocks: &[Block], uses: &DefUse, work: &Work) -> Result<[usize; 3], Reason> {
    let ordered = blocks
        .iter()
        .enumerate()
        .all(|(i, b)| b.parents.iter().all(|&p| p < i));
    let mut defs = HashSet::new();
    let mut pairs = 0;
    let mut routes = 0u32;
    for (i, r) in uses.reads.iter().enumerate() {
        let definitions = uses.definitions_of(i, work)?;
        if definitions.is_empty() {
            return Err(Reason::UnclearLink);
        }
        pairs += definitions.len();
        defs.extend(definitions);
        let count = if ordered { forward } else { cyclic };
        let more = count(blocks, r.block as usize, r.variable, work)?;
        routes = routes.checked_add(more).ok_or(Reason::TooLarge)?;
    }
    if routes == 0 {
        return Err(Reason::Undefined);
    }
    Ok([defs.len(), pairs, routes as usize])
}

#[derive(Default)]
struct Seen<'a> {
    defs: HashSet<usize>,
    pairs: HashSet<(usize, usize)>,
    routes: HashSet<(usize, usize, &'a [usize])>,
}

impl<'a> Seen<'a> {
    fn visit(
        &mut self,
        blocks: &[Block],
        graph: &FlowGraph,
        call: &'a [usize],
        work: &Work,
    ) -> Result<(), Reason> {
        let mut latest = HashMap::<u32, (usize, usize)>::new();
        let mut on_route = HashSet::new();
        let mut at = 0u32;
        for (i, &edge) in call.iter().enumerate() {
            let block = &blocks[at as usize];
            work.draw(1 + (block.reads.len() + block.writes.len()) as u64)?;
            for &(read, var) in &block.reads {
                let &(def, start) = latest.get(&var).ok_or(Reason::UnclearLink)?;
                self.defs.insert(def);
                self.pairs.insert((def, read));
                let route = &call[start..i];
                work.draw(1 + route.len() as u64)?;
                on_route.clear();
                // Only the two endpoints may coincide.
                if route.iter().all(|&j| on_route.insert(graph.edges[j].from))
                    && (!on_route.contains(&at) || graph.edges[route[0]].from == at)
                {
                    self.routes.insert((def, read, route));
                }
            }
            for (&var, &d) in &block.writes {
                latest.insert(var, (d, i));
            }
            at = graph.edges[edge].to;
        }
        Ok(())
    }
}

pub(super) fn coverage(
    function: &KeptFunction,
    graph: &FlowGraph,
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<[(u32, u32); 3], Reason> {
    let uses = graph.recorded_uses(function, work)?;
    let blocks = index(graph, &uses, work)?;
    let totals = possible(&blocks, &uses, work)?;
    let mut seen = Seen::default();
    let mut distinct = HashSet::new();
    for call in calls {
        work.draw(call.len() as u64)?;
        if distinct.insert(call.as_slice()) {
            seen.visit(&blocks, graph, call, work)?;
        }
    }
    let counts = [seen.defs.len(), seen.pairs.len(), seen.routes.len()];
    let mut result = [(0, 0); 3];
    for i in 0..3 {
        if counts[i] > totals[i] {
            return Err(Reason::UnclearLink);
        }
        result[i] = (
            u32::try_from(counts[i]).map_err(|_error| Reason::TooLarge)?,
            u32::try_from(totals[i]).map_err(|_error| Reason::TooLarge)?,
        );
    }
    Ok(result)
}
