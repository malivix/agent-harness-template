//! Count paths between entry, exit and successive trips through loops.

use crate::engine::answer::{Bound, Reason, Value};
use crate::engine::{FlowEdge, FlowGraph, Work};

const LIMIT: u64 = 1 << 63;

/// Cutting a loop edge gives one way out at its source and a fresh way in
/// at its destination. Keep parallel branches even when they join immediately.
pub(super) fn count(graph: &FlowGraph, work: &Work) -> Result<Value, Reason> {
    let total = number(graph.blocks.len(), &graph.edges, work, |_, _| {})?;
    let mut result = Value::count(total);
    if total == LIMIT {
        result.bound = Bound::AtLeast;
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug, Default)]
struct Offset {
    add: u64,
    restart: Option<u64>,
}

fn number(
    n: usize,
    edges: &[FlowEdge],
    work: &Work,
    mut record: impl FnMut(usize, Offset),
) -> Result<u64, Reason> {
    work.draw(n as u64 * 4 + edges.len() as u64 * 4)?;
    if n < 2 {
        return Err(Reason::UnknownForm);
    }
    let mut next = vec![Vec::new(); n];
    for (i, edge) in edges.iter().enumerate() {
        if edge.from as usize >= n - 1 || edge.to as usize >= n {
            return Err(Reason::UnknownForm);
        }
        next[edge.from as usize].push(i);
    }

    // Only an edge to an ancestor in this walk closes a cycle. A continue
    // can go forward to an update and a backwards goto can run just once.
    let mut active = vec![false; n];
    let mut ways = vec![0_u64; n];
    ways[n - 1] = 1;
    let mut cuts = Vec::new();
    let mut stack = vec![(0, 0)];
    active[0] = true;
    while let Some((block, index)) = stack.last_mut() {
        let at = *block;
        let Some(&i) = next[at].get(*index) else {
            if ways[at] == 0 {
                return Err(Reason::UnknownForm);
            }
            active[at] = false;
            stack.pop();
            continue;
        };
        let to = edges[i].to as usize;
        let add = ways[at];
        let suffix = if active[to] {
            cuts.push((i, add));
            1
        } else if ways[to] == 0 {
            active[to] = true;
            stack.push((to, 0));
            continue;
        } else {
            record(i, Offset { add, restart: None });
            ways[to]
        };
        ways[at] = add.saturating_add(suffix).min(LIMIT);
        *index += 1;
    }
    let mut total = ways[0];
    for (i, add) in cuts {
        record(
            i,
            Offset {
                add,
                restart: Some(total),
            },
        );
        total = total.saturating_add(ways[edges[i].to as usize]).min(LIMIT);
    }
    Ok(total)
}

/// A recorded walk uses edge positions, even if two branches have
/// identical endpoints. Only one offset is needed per edge.
struct Numbering {
    total: u64,
    exit: usize,
    steps: Vec<(FlowEdge, Offset)>,
}
impl Numbering {
    fn new(n: usize, edges: &[FlowEdge], work: &Work) -> Result<Self, Reason> {
        work.draw(edges.len() as u64)?;
        let mut steps = edges
            .iter()
            .map(|&edge| (edge, Offset::default()))
            .collect::<Vec<_>>();
        let total = number(n, edges, work, |i, offset| steps[i].1 = offset)?;
        Ok(Self {
            total,
            exit: n - 1,
            steps,
        })
    }
    fn walk(&self, edges: &[usize]) -> Result<Vec<u64>, Reason> {
        if self.total == LIMIT {
            return Err(Reason::TooLarge);
        }
        let mut numbers = Vec::new();
        let mut block = 0;
        let mut code = 0;
        for &i in edges {
            let &(edge, offset) = self.steps.get(i).ok_or(Reason::UnknownForm)?;
            if edge.from as usize != block {
                return Err(Reason::UnknownForm);
            }
            block = edge.to as usize;
            code += offset.add;
            if let Some(restart) = offset.restart {
                numbers.push(code);
                code = restart;
            }
        }
        if block != self.exit {
            return Err(Reason::ReportCut);
        }
        numbers.push(code);
        Ok(numbers)
    }
}

impl FlowGraph {
    /// Count unique segments of complete calls using a single set of offsets.
    pub(crate) fn observed_segments(
        &self,
        calls: &[Vec<usize>],
        work: &Work,
    ) -> Result<(u64, Vec<u64>), Reason> {
        let graph = Numbering::new(self.blocks.len(), &self.edges, work)?;
        let mut visited = std::collections::BTreeSet::new();
        for call in calls {
            work.draw(1 + call.len() as u64)?;
            visited.extend(graph.walk(call)?);
        }
        Ok((graph.total, visited.into_iter().collect()))
    }

    /// Number the acyclic segments of one complete invocation in edge order.
    /// Each element of `walk` is an index in this graph's edges.
    ///
    /// # Errors
    ///
    /// An incomplete or inconsistent walk, a saturated count or exhausted work.
    pub fn path_numbers(&self, walk: &[usize], work: &Work) -> Result<Vec<u64>, Reason> {
        work.draw(walk.len() as u64)?;
        Numbering::new(self.blocks.len(), &self.edges, work)?.walk(walk)
    }
}

#[cfg(test)]
mod tests;
