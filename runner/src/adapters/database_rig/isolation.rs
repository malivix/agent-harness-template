//! Committed transactions on initially empty lists. Each read precedes
//! the transaction's appends. An append stores the unique writer ID.
use super::{EvidenceFact, Reason, records};
use crate::engine::{Graph, Work, facts::FactSet};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Level {
    ReadCommitted,
    Serializable,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    revision: String,
    complete: bool,
    count: usize,
    level: Level,
    seed: u32,
    name: String,
    path: String,
    line: u32,
    transactions: Vec<Transaction>,
    lists: Vec<(String, Vec<u32>)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transaction {
    id: u32,
    reads: Vec<(String, Vec<u32>)>,
    appends: Vec<String>,
}

#[derive(Default, PartialEq, Eq)]
struct Shape<'a> {
    keys: BTreeSet<&'a str>,
    reads: BTreeSet<(u32, &'a str)>,
    writes: BTreeSet<(u32, &'a str)>,
    ids: BTreeMap<u32, u32>,
}

impl History {
    fn shape(&self) -> Result<Shape<'_>, Reason> {
        if !self.complete
            || self.transactions.len() != self.count
            || self.count < 2
            || self.lists.is_empty()
        {
            return Err(Reason::ReportCut);
        }
        if self.line == 0
            || self.path.len() > 4096
            || !records::valid_target(&self.name, &self.path)
        {
            return Err(Reason::UnknownForm);
        }
        let mut shape = Shape::default();
        for (key, _) in &self.lists {
            if !records::label(key) || !shape.keys.insert(key) {
                return Err(Reason::UnclearLink);
            }
        }
        for tx in &self.transactions {
            if tx.reads.is_empty() && tx.appends.is_empty() {
                return Err(Reason::ReportCut);
            }
            for (key, _) in &tx.reads {
                if !shape.keys.contains(key.as_str()) || !shape.reads.insert((tx.id, key)) {
                    return Err(Reason::UnclearLink);
                }
            }
            for key in &tx.appends {
                if !shape.keys.contains(key.as_str()) || !shape.writes.insert((tx.id, key)) {
                    return Err(Reason::UnclearLink);
                }
            }
        }
        if shape.writes.is_empty() {
            return Err(Reason::ReportCut);
        }
        for (index, id) in self
            .transactions
            .iter()
            .map(|t| t.id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .enumerate()
        {
            shape
                .ids
                .insert(id, u32::try_from(index).map_err(|_error| Reason::TooLarge)?);
        }
        if shape.ids.len() != self.count {
            return Err(Reason::UnclearLink);
        }
        Ok(shape)
    }
}

#[derive(Default)]
struct Edges {
    writes: Vec<(u32, u32)>,
    observed: Vec<(u32, u32)>,
    missed: Vec<(u32, u32)>,
}

impl Edges {
    fn infer(history: &History, shape: &Shape<'_>) -> Result<Self, Reason> {
        let mut lists = BTreeMap::new();
        let mut expected = shape.writes.clone();
        let mut edges = Self::default();
        for (key, values) in &history.lists {
            let mut last = None;
            for &writer in values {
                if !expected.remove(&(writer, key)) {
                    return Err(Reason::UnclearLink);
                }
                let node = shape.ids[&writer];
                if let Some(from) = last {
                    edges.writes.push((from, node));
                }
                last = Some(node);
            }
            lists.insert(key, values);
        }
        if !expected.is_empty() {
            return Err(Reason::ReportCut);
        }
        for tx in &history.transactions {
            let reader = shape.ids[&tx.id];
            for (key, seen) in &tx.reads {
                let all = lists[key];
                if !all.starts_with(seen) || seen.contains(&tx.id) {
                    return Err(Reason::UnclearLink);
                }
                // Earlier writers already reach the last observed writer.
                if let Some(writer) = seen.last() {
                    edges.observed.push((shape.ids[writer], reader));
                }
                // The first unseen writer reaches all subsequent ones. An
                // append by the reader itself already carries this ordering.
                if let Some(next) = all.get(seen.len()).filter(|&&id| id != tx.id) {
                    edges.missed.push((reader, shape.ids[next]));
                }
            }
        }
        Ok(edges)
    }

    fn classify(self, count: usize, level: Level) -> Result<Vec<&'static str>, Reason> {
        let n = u32::try_from(count).map_err(|_error| Reason::TooLarge)?;
        let work = Work::new(3_000_000, None, FactSet::default());
        // A class needs a cycle containing an edge of that type. An
        // independent cycle already present in the graph cannot prove it.
        let cycle = |edges: &[(u32, u32)], start: usize| -> Result<bool, Reason> {
            if start == edges.len() {
                return Ok(false);
            }
            let parts = Graph::from_edges(n, edges)?.components(&work)?;
            Ok(edges[start..]
                .iter()
                .any(|&(from, to)| parts.of[from as usize] == parts.of[to as usize]))
        };
        let mut classes = Vec::new();
        let mut edges = self.writes;
        if cycle(&edges, 0)? {
            classes.push("G0");
        }
        let reads = edges.len();
        edges.extend(self.observed);
        if cycle(&edges, reads)? {
            classes.push("G1c");
        }
        if level == Level::Serializable {
            let missed = edges.len();
            edges.extend(self.missed);
            if cycle(&edges, missed)? {
                classes.push("G2");
            }
        }
        if classes.is_empty() {
            classes.push("none");
        }
        Ok(classes)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, previous) = super::snapshots::<History>(text, tree, bases, |s| &s.revision)?;
    let shape = head.shape()?;
    let classes = Edges::infer(&head, &shape)?.classify(head.count, head.level)?;
    let mut history = Vec::new();
    for old in &previous {
        if head.name != old.name
            || head.seed != old.seed
            || head.level != old.level
            || shape != old.shape()?
        {
            return Err(Reason::UnclearLink);
        }
        let before = Edges::infer(old, &shape)?.classify(old.count, old.level)?;
        history.push(before);
    }
    let mut facts = Vec::new();
    for result in classes {
        let prior: Vec<_> = history
            .iter()
            .map(|old| result != "none" && old.contains(&result))
            .collect();
        facts.push(EvidenceFact {
            row: "isolation-anomalies".into(),
            item: item.into(),
            name: Some(head.name.clone()),
            path: Some(head.path.clone()),
            line: Some(head.line),
            unit: Some(result.into()),
            value: f64::from(u8::from(result != "none")),
            base: match prior.as_slice() {
                [failed] => Some(f64::from(u8::from(*failed))),
                _ => None,
            },
            tries: None,
            text: Some(
                serde_json::to_string(&(head.count, prior))
                    .map_err(|_error| Reason::UnknownForm)?,
            ),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
