//! Maximal simple paths and consecutive edge pairs, within individual calls.
#[cfg(test)]
mod tests;

use crate::engine::{FlowEdge, Work, answer::Reason};
use std::collections::HashSet;

struct Graph {
    before: Vec<Vec<usize>>,
    after: Vec<Vec<(usize, usize)>>,
}

#[derive(Default)]
struct Frame {
    at: usize,
    next: usize,
    extended: bool,
}

fn keep(all: &mut Vec<Vec<usize>>, path: &[usize], work: &Work) -> Result<(), Reason> {
    if all.len() >= 64 {
        return Err(Reason::TooLarge);
    }
    work.draw(path.len() as u64)?;
    all.push(path.to_vec());
    Ok(())
}

impl Graph {
    fn new(n: usize, edges: &[FlowEdge]) -> Result<Self, Reason> {
        super::basis::dimension(n, edges)?;
        let mut before = vec![Vec::new(); n];
        let mut after = vec![Vec::new(); n];
        for (i, e) in edges.iter().enumerate() {
            before[e.to as usize].push(e.from as usize);
            after[e.from as usize].push((i, e.to as usize));
        }
        Ok(Self { before, after })
    }

    // Only the first block may repeat, and then only as the last block.
    // Trying every start counts each rotation of a cycle in its own right.
    fn paths(&self, work: &Work) -> Result<Vec<Vec<usize>>, Reason> {
        let mut all = Vec::new();
        let mut visited = vec![false; self.before.len()];
        for start in 0..self.before.len() {
            self.extend(start, &mut visited, &mut all, work)?;
        }
        Ok(all)
    }

    fn extend(
        &self,
        start: usize,
        visited: &mut [bool],
        all: &mut Vec<Vec<usize>>,
        work: &Work,
    ) -> Result<(), Reason> {
        let mut stack = Vec::new();
        let mut path = Vec::new();
        let parents = &self.before[start];
        visited[start] = true;
        stack.push(Frame {
            at: start,
            ..Frame::default()
        });
        while let Some(frame) = stack.last_mut() {
            work.draw(1)?;
            let end = frame.at;
            if let Some(&(edge, to)) = self.after[end].get(frame.next) {
                frame.next += 1;
                if to == start {
                    frame.extended = true;
                    path.push(edge);
                    keep(all, &path, work)?;
                    path.pop();
                } else if !visited[to] {
                    frame.extended = true;
                    visited[to] = true;
                    path.push(edge);
                    stack.push(Frame {
                        at: to,
                        ..Frame::default()
                    });
                }
                continue;
            }
            if !frame.extended && !path.is_empty() {
                work.draw(parents.len() as u64)?;
                // A predecessor equal to the end would close a longer cycle.
                if parents.iter().all(|&p| p != end && visited[p]) {
                    keep(all, &path, work)?;
                }
            }
            visited[end] = false;
            stack.pop();
            path.pop();
        }
        Ok(())
    }

    // With only forward edges, every prime path starts at entry and ends
    // at exit. A complete walk therefore matches exactly one prime path.
    fn forward(&self, ran: usize) -> Result<(u32, u32), Reason> {
        let mut counts = vec![0_u32; self.after.len()];
        let exit = counts.len() - 1;
        counts[exit] = 1;
        for i in (0..exit).rev() {
            for &(_, to) in &self.after[i] {
                counts[i] += counts[to];
                if counts[i] > 64 {
                    return Err(Reason::TooLarge);
                }
            }
        }
        Ok((
            u32::try_from(ran).map_err(|_error| Reason::TooLarge)?,
            counts[0],
        ))
    }
}

fn matched(path: &[usize], calls: &[&[usize]], work: &Work) -> Result<bool, Reason> {
    for call in calls {
        work.draw(1)?;
        for window in call.windows(path.len()) {
            work.draw(path.len() as u64)?;
            if window == path {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(super) fn of(
    n: usize,
    edges: &[FlowEdge],
    calls: &[Vec<usize>],
    work: &Work,
) -> Result<[(u32, u32); 2], Reason> {
    work.draw((n as u64 + edges.len() as u64) * 5)?;
    let graph = Graph::new(n, edges)?;
    let mut distinct = HashSet::new();
    let mut walks = Vec::new();
    for call in calls {
        work.draw(call.len() as u64)?;
        if distinct.insert(call.as_slice()) {
            walks.push(call.as_slice());
        }
    }
    let prime = if edges.iter().all(|edge| edge.from < edge.to) {
        graph.forward(walks.len())?
    } else {
        let paths = graph.paths(work)?;
        let mut ran = 0;
        for path in &paths {
            ran += u32::from(matched(path, &walks, work)?);
        }
        (
            ran,
            u32::try_from(paths.len()).map_err(|_error| Reason::TooLarge)?,
        )
    };
    let pairs = graph
        .before
        .iter()
        .zip(&graph.after)
        .map(|(a, b)| a.len() * b.len())
        .sum::<usize>();
    let mut taken = HashSet::new();
    for call in walks {
        work.draw(call.len() as u64)?;
        for pair in call.windows(2) {
            taken.insert((pair[0], pair[1]));
        }
    }
    let small = |v| u32::try_from(v).map_err(|_error| Reason::TooLarge);
    if prime.1 == 0 || pairs == 0 {
        return Err(Reason::Undefined);
    }
    Ok([prime, (small(taken.len())?, small(pairs)?)])
}
