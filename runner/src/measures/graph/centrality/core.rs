//! Core numbers by peeling an undirected simple graph in degree order.
use crate::engine::answer::Reason;
use crate::engine::{Graph, Work};

pub(super) fn peel(n: u32, pairs: &[(u32, u32)], work: &Work) -> Result<Vec<u32>, Reason> {
    work.draw(1 + u64::from(n) * 5 + pairs.len() as u64 * 4)?;
    let edges: Vec<_> = pairs.iter().flat_map(|&(a, b)| [(a, b), (b, a)]).collect();
    let graph = Graph::from_edges(n, &edges)?;
    let mut degree = Vec::with_capacity(n as usize);
    let mut first = vec![0usize; n as usize];
    for v in 0..n {
        let d = graph.targets(v).len();
        first[d] += 1;
        degree.push(u32::try_from(d).map_err(|_size| Reason::TooLarge)?);
    }
    let mut offset = 0;
    for count in &mut first {
        offset += *count;
        *count = offset;
    }
    // Place each node at the back of its bucket, leaving the start in first.
    let mut position = vec![0usize; n as usize];
    let mut order = vec![0u32; n as usize];
    for v in 0..n {
        let index = v as usize;
        let slot = &mut first[degree[index] as usize];
        *slot -= 1;
        order[*slot] = v;
        position[index] = *slot;
    }
    for i in 0..order.len() {
        let v = order[i];
        let k = degree[v as usize];
        for &w in graph.targets(v) {
            let j = w as usize;
            if degree[j] <= k {
                continue;
            }
            // Swap w to the front of its bucket and extend the previous one.
            let slot = &mut first[degree[j] as usize];
            let other = order[*slot] as usize;
            order.swap(position[j], *slot);
            position.swap(j, other);
            *slot += 1;
            degree[j] -= 1;
        }
    }
    Ok(degree)
}
