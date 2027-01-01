//! Count paths between entry, exit and successive trips through loops.

use crate::engine::answer::{Bound, Reason, Value};
use crate::engine::{FlowGraph, Work};

const LIMIT: u64 = 1 << 63;

/// Cutting a loop edge gives one way out at its source and a fresh way in
/// at its destination. Keep parallel branches even when they join immediately.
pub(super) fn count(graph: &FlowGraph, work: &Work) -> Result<Value, Reason> {
    let n = graph.blocks.len();
    work.draw(n as u64 * 4 + graph.edges.len() as u64 * 4)?;
    let mut next = vec![Vec::new(); n];
    for edge in &graph.edges {
        next[edge.from as usize].push(edge.to as usize);
    }

    // Only an edge to an ancestor in this walk closes a cycle. A continue
    // can go forward to an update and a backwards goto can run just once.
    let mut active = vec![false; n];
    let mut ways = vec![0_u64; n];
    ways[n - 1] = 1;
    let mut starts = vec![0];
    let mut stack = vec![(0, 0)];
    active[0] = true;
    while let Some((block, index)) = stack.last_mut() {
        let at = *block;
        let Some(&to) = next[at].get(*index) else {
            if ways[at] == 0 {
                return Err(Reason::UnknownForm);
            }
            active[at] = false;
            stack.pop();
            continue;
        };
        let suffix = if active[to] {
            starts.push(to);
            1
        } else if ways[to] == 0 {
            active[to] = true;
            stack.push((to, 0));
            continue;
        } else {
            ways[to]
        };
        ways[at] = ways[at].saturating_add(suffix).min(LIMIT);
        *index += 1;
    }
    let total = starts
        .into_iter()
        .fold(0_u64, |sum, at| sum.saturating_add(ways[at]).min(LIMIT));
    let mut result = Value::count(total);
    if total == LIMIT {
        result.bound = Bound::AtLeast;
    }
    Ok(result)
}
