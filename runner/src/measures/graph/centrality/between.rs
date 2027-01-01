//! Directed Brandes accumulation. Traverse shortest-path edges twice,
//! using the original adjacency lists instead of storing predecessors.
use crate::engine::answer::Reason;
use crate::engine::{Graph, Work};
use crate::fixture::Random;

const EXACT: u32 = 5000;
const SAMPLE: u32 = 128;
const SEED: u64 = 20_270_101;

fn starts(n: u32) -> Vec<u32> {
    let mut nodes: Vec<_> = (0..n).collect();
    if n > EXACT {
        let mut random = Random::new(SEED);
        for i in 0..SAMPLE {
            let j = i + random.below(n - i);
            nodes.swap(i as usize, j as usize);
        }
        nodes.truncate(SAMPLE as usize);
    }
    nodes
}

struct Search {
    order: Vec<u32>,
    depth: Vec<u32>,
    paths: Vec<f64>,
    credit: Vec<f64>,
}
impl Search {
    fn add(
        &mut self,
        source: u32,
        graph: &Graph,
        scores: &mut [f64],
        work: &Work,
    ) -> Result<(), Reason> {
        self.order.push(source);
        self.depth[source as usize] = 0;
        self.paths[source as usize] = 1.0;
        let mut i = 0;
        while let Some(&v) = self.order.get(i) {
            i += 1;
            let targets = graph.targets(v);
            work.draw(2 + 2 * targets.len() as u64)?;
            let depth = self.depth[v as usize] + 1;
            for &w in targets {
                let j = w as usize;
                if self.depth[j] == u32::MAX {
                    self.depth[j] = depth;
                    self.order.push(w);
                }
                if self.depth[j] != depth {
                    continue;
                }
                self.paths[j] += self.paths[v as usize];
                if !self.paths[j].is_finite() {
                    return Err(Reason::TooLarge);
                }
            }
        }
        for &v in self.order.iter().rev() {
            let index = v as usize;
            if v == source {
                continue;
            }
            let mut credit = 0.0;
            for &w in graph.targets(v) {
                let j = w as usize;
                if self.depth[j] == self.depth[index] + 1 {
                    credit += (self.paths[index] / self.paths[j]) * (1.0 + self.credit[j]);
                }
            }
            self.credit[index] = credit;
            scores[index] += credit;
        }
        for v in self.order.drain(..) {
            self.depth[v as usize] = u32::MAX;
            self.paths[v as usize] = 0.0;
        }
        Ok(())
    }
}

pub(super) struct ResultSet {
    pub(super) values: Vec<f64>,
    pub(super) sampled: bool,
}

pub(super) fn compute(n: u32, graph: &Graph, work: &Work) -> Result<ResultSet, Reason> {
    if n < 3 {
        return Err(Reason::Undefined);
    }
    work.draw(1 + u64::from(n) * 7)?;
    let sources = starts(n);
    let mut scores = vec![0.0; n as usize];
    let mut search = Search {
        order: Vec::with_capacity(n as usize),
        depth: vec![u32::MAX; n as usize],
        paths: vec![0.0; n as usize],
        credit: vec![0.0; n as usize],
    };
    let count = u32::try_from(sources.len()).map_err(|_size| Reason::TooLarge)?;
    let mut eligible = vec![count; n as usize];
    for source in sources {
        eligible[source as usize] -= 1;
        search.add(source, graph, &mut scores, work)?;
    }
    for (score, others) in scores.iter_mut().zip(eligible) {
        *score /= f64::from(others) * f64::from(n - 2);
    }
    Ok(ResultSet {
        values: scores,
        sampled: count < n,
    })
}

pub(super) fn note(side: &str) -> String {
    format!(
        "{side} estimated from {SAMPLE} starting modules with seed {SEED}. Exact betweenness is computed only up to {EXACT} modules."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn large_graph_uses_reproducible_distinct_sources() {
        assert_eq!(starts(EXACT).len(), EXACT as usize);
        let sample = starts(EXACT + 1);
        assert_eq!(sample, starts(EXACT + 1));
        assert_eq!(
            sample.iter().collect::<BTreeSet<_>>().len(),
            SAMPLE as usize
        );
        let pairs: Vec<_> = (1..=EXACT).flat_map(|i| [(i, 0), (0, i)]).collect();
        let graph = Graph::from_edges(EXACT + 1, &pairs).unwrap();
        let work = Work::new(10_000_000, None, crate::engine::facts::FactSet::default());
        let result = compute(EXACT + 1, &graph, &work).unwrap();
        assert!(result.sampled);
        assert!((result.values[0] - 1.0).abs() < 1e-10);
        assert!(result.values[1..].iter().all(|v| v.abs() < 1e-10));
    }
}
