//! Rank, shortest paths and core membership. Each quantity has its own population.
mod between;
mod core;
use super::{Before, side::Side};
use crate::engine::answer::{Amount, BaseValue, Gap, Reason, Rests, Sides, Value};
use crate::engine::{Graph, Project, Work};
use crate::measures::{Answers, MeasureId, View};
pub(super) const ROW: MeasureId = MeasureId("centrality-k-core");
const RANK: &str = "PageRank";
const CORE: &str = "core number";
const BETWEEN: &str = "betweenness";

fn ranks(n: u32, graph: &Graph, work: &Work) -> Result<Vec<f64>, Reason> {
    const DAMPING: f64 = 0.85;
    let count = f64::from(n);
    let mut scores = vec![1.0 / count; n as usize];
    let mut next = vec![0.0; n as usize];
    for _ in 0..50 {
        let mut dangling = 0.0;
        next.fill(0.0);
        work.draw(u64::from(n) * 3)?;
        for v in 0..n {
            let targets = graph.targets(v);
            let mass = scores[v as usize];
            if targets.is_empty() {
                dangling += mass;
                continue;
            }
            work.draw(targets.len() as u64)?;
            let degree = u32::try_from(targets.len()).map_err(|_size| Reason::TooLarge)?;
            let part = mass / f64::from(degree);
            for &w in targets {
                next[w as usize] += part;
            }
        }
        let uniform = (1.0 - DAMPING + DAMPING * dangling) / count;
        for score in &mut next {
            *score = uniform + DAMPING * *score;
        }
        std::mem::swap(&mut scores, &mut next);
    }
    Ok(scores)
}

struct Network<'a> {
    side: Side<'a>,
    index: Vec<usize>,
    nodes: u32,
    graph: Graph,
    rank: Vec<f64>,
    core: Vec<u32>,
}
impl<'a> Network<'a> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let side = Side::resolved(project, work)?;
        work.draw(1 + u64::from(side.count()) * 4 + side.edges.len() as u64 * 2)?;
        // A Go package may span files. Only representatives get a walker's mass.
        let mut index = vec![0usize; side.count() as usize];
        let mut nodes = 0u32;
        for module in side.modules() {
            index[module as usize] = nodes as usize;
            nodes += 1;
        }
        if nodes == 0 {
            return Err(Reason::Undefined);
        }
        let dense = |m: u32| u32::try_from(index[m as usize]).map_err(|_size| Reason::TooLarge);
        let mut pairs = Vec::with_capacity(side.edges.len());
        for edge in &side.edges {
            pairs.push((dense(edge.from)?, dense(edge.to)?));
        }
        let graph = Graph::from_edges(nodes, &pairs)?;
        let core = core::peel(nodes, &pairs, work)?;
        let rank = ranks(nodes, &graph, work)?;
        Ok(Self {
            side,
            index,
            nodes,
            graph,
            rank,
            core,
        })
    }

    fn between(&self, work: &Work) -> Result<between::ResultSet, Reason> {
        between::compute(self.nodes, &self.graph, work)
    }
}
#[derive(Clone, Copy)]
enum Metric<'a> {
    Rank,
    Core,
    Between(
        &'a between::ResultSet,
        &'a [Result<between::ResultSet, Reason>],
    ),
}

impl Metric<'_> {
    fn name(&self) -> &'static str {
        match self {
            Self::Rank => RANK,
            Self::Core => CORE,
            Self::Between(..) => BETWEEN,
        }
    }
    fn value(&self, network: &Network<'_>, j: usize) -> Value {
        match self {
            Self::Rank => number(network.rank[j]),
            Self::Core => Value::count(u64::from(network.core[j])),
            Self::Between(now, _) => number(now.values[j]),
        }
    }
    fn old(&self, i: usize, base: &Before<Network<'_>>, module: u32) -> BaseValue {
        let at = |m: u32| base.network.index[m as usize];
        if let Self::Between(_, before) = self {
            let values = match &before[i] {
                Ok(side) => &side.values,
                Err(reason) => return BaseValue::Unknown(*reason),
            };
            return base.twins.value(module, |m| number(values[at(m)]));
        }
        base.twins
            .value(module, |m| self.value(&base.network, at(m)))
    }
    fn note(&self) -> Option<String> {
        let Self::Between(now, bases) = self else {
            return None;
        };
        let previous = bases.iter().flatten().any(|side| side.sampled);
        let side = match (now.sampled, previous) {
            (true, true) => "Current and previous values",
            (true, false) => "Current values",
            (false, true) => "Previous values",
            (false, false) => return None,
        };
        Some(between::note(side))
    }
}
fn report(
    head: &Network<'_>,
    bases: &[Before<Network<'_>>],
    out: &mut Answers<'_>,
    metric: Metric<'_>,
) {
    let name = metric.name();
    let note = metric.note();
    let mut population = Vec::with_capacity(head.nodes as usize);
    for module in head.side.modules() {
        let own = metric.value(head, head.index[module as usize]);
        population.extend(own.amount.as_number());
        let bases = bases
            .iter()
            .enumerate()
            .map(|(i, base)| metric.old(i, base, module))
            .collect();
        let place = head.side.place(module).named(name);
        if let Some(text) = &note {
            out.explain(ROW, &place, text.clone());
        }
        out.value(ROW, place, Sides { head: own, bases }, Rests::OnScope);
    }
    out.distribution(ROW, name, population);
}
fn number(x: f64) -> Value {
    Value::exact(Amount::Number(x))
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let (head, bases) = super::compared(view, Network::new, |g| &g.side, 6)?;
        out.looked(ROW, u64::from(head.nodes));
        report(&head, &bases, out, Metric::Rank);
        report(&head, &bases, out, Metric::Core);
        // Keep rank and core when the exact shortest-path traversal cannot finish.
        let result = view.remaining(|view| {
            let now = head.between(view.work())?;
            let before = bases
                .iter()
                .map(|base| base.network.between(view.work()))
                .collect::<Vec<_>>();
            report(&head, &bases, out, Metric::Between(&now, &before));
            Ok(())
        });
        if let Err(reason) = result {
            out.unresolved_item(ROW, Gap::whole(reason));
        }
        Ok(())
    })
    .map_err(Gap::whole)
}
