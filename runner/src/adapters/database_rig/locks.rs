//! Ordered exclusive acquisitions from a completed database driver log.
use super::{EvidenceFact, Reason, records};
use crate::engine::{Graph, Work, facts::FactSet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

const ROW: &str = "db-lock-order-cycles";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    version: String,
    revision: String,
    complete: bool,
    store: String,
    granularity: String,
    count: usize,
    transactions: Vec<Transaction>,
    production: Option<Rate>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transaction {
    id: u32,
    operation: String,
    path: String,
    line: u32,
    locks: Vec<String>,
    outcome: Outcome,
    retry_of: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Committed,
    Deadlock,
    Serialization,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rate {
    pub(crate) deadlocks: u32,
    pub(crate) transactions: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LockCounts {
    pub(crate) transactions: usize,
    pub(crate) cycles: usize,
    pub(crate) deadlocks: usize,
    pub(crate) serialization: usize,
    pub(crate) unretried: usize,
    pub(crate) production: Option<Rate>,
}

impl Transaction {
    fn finding(&self, item: &str, name: String, text: String) -> EvidenceFact {
        EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(name),
            text: Some(text),
            value: 1.0,
            unit: None,
            base: None,
            tries: None,
        }
    }
}

#[derive(Default)]
struct Order<'a> {
    numbers: HashMap<&'a str, u32>,
    labels: Vec<&'a str>,
    // Each edge retains its transaction so a cycle can point to an actual writer.
    edges: Vec<(u32, u32)>,
    writers: Vec<&'a Transaction>,
}

impl<'a> Order<'a> {
    fn record(&mut self, tx: &'a Transaction) -> Result<(), Reason> {
        let mut held = HashSet::new();
        let mut previous = None;
        for lock in &tx.locks {
            if !records::label(lock) {
                return Err(Reason::UnknownForm);
            }
            let next = u32::try_from(self.numbers.len()).map_err(|_error| Reason::TooLarge)?;
            let id = *self.numbers.entry(lock).or_insert_with(|| {
                self.labels.push(lock);
                next
            });
            // Locks last until the transaction ends. Adjacent first acquisitions
            // preserve reachability without listing every pair of held locks.
            if !held.insert(id) {
                continue;
            }
            if let Some(last) = previous {
                self.edges.push((last, id));
                self.writers.push(tx);
            }
            previous = Some(id);
        }
        Ok(())
    }

    fn cycles(&self, item: &str, store: &str, level: &str) -> Result<Vec<EvidenceFact>, Reason> {
        let n = u32::try_from(self.numbers.len()).map_err(|_error| Reason::TooLarge)?;
        let graph = Graph::from_edges(n, &self.edges)?;
        let work = Work::new(1_000_000, None, FactSet::default());
        let parts = graph.components(&work)?;
        let mut groups = vec![Vec::new(); parts.count as usize];
        for (&name, &group) in self.labels.iter().zip(&parts.of) {
            groups[group as usize].push(name);
        }
        let mut anchors = BTreeMap::new();
        for (&(from, to), &tx) in self.edges.iter().zip(&self.writers) {
            let group = parts.of[from as usize];
            if group != parts.of[to as usize] {
                continue;
            }
            let key = (&tx.path, tx.line, &tx.operation, tx.id);
            let anchor = anchors.entry(group).or_insert((key, tx));
            if key < anchor.0 {
                *anchor = (key, tx);
            }
        }
        let mut facts = Vec::new();
        for (group, (_, tx)) in anchors {
            let names = &mut groups[group as usize];
            names.sort_unstable();
            let name = format!("{store} / {}", names.join("+"));
            facts.push(tx.finding(
                item,
                name,
                format!(
                    "The test took {level} locks in a cyclic order. This can cause a deadlock."
                ),
            ));
        }
        Ok(facts)
    }
}

impl Report {
    fn inspect(&self, item: &str, counts: &mut LockCounts) -> Result<Vec<EvidenceFact>, Reason> {
        if !self.complete || self.transactions.len() != self.count || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        if !records::label(&self.store) || !matches!(self.granularity.as_str(), "table" | "row") {
            return Err(Reason::UnknownForm);
        }
        let mut order = Order::default();
        let mut seen = HashSet::new();
        let mut waiting = BTreeMap::<u32, &Transaction>::new();
        for tx in &self.transactions {
            if tx.line == 0
                || tx.path.len() > 4096
                || !records::valid_target(&tx.operation, &tx.path)
                || !seen.insert(tx.id)
            {
                return Err(Reason::UnclearLink);
            }
            if let Some(id) = tx.retry_of {
                let old = waiting.remove(&id).ok_or(Reason::UnclearLink)?;
                if old.operation != tx.operation {
                    return Err(Reason::UnclearLink);
                }
            }
            order.record(tx)?;
            match tx.outcome {
                Outcome::Committed => continue,
                Outcome::Deadlock => counts.deadlocks += 1,
                Outcome::Serialization => counts.serialization += 1,
            }
            waiting.insert(tx.id, tx);
        }
        let mut facts = order.cycles(item, &self.store, &self.granularity)?;
        counts.transactions = self.count;
        counts.cycles = facts.len();
        counts.unretried = waiting.len();
        for (id, tx) in waiting {
            let error = if tx.outcome == Outcome::Deadlock {
                "deadlock"
            } else {
                "serialization error"
            };
            facts.push(tx.finding(
                item,
                format!("{} / {} attempt {id}", self.store, tx.operation),
                format!("No retry followed this {error} in the test."),
            ));
        }
        Ok(facts)
    }
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    super::validate(
        report.format,
        &report.producer,
        &report.version,
        &report.revision,
        tree,
    )?;
    if report
        .production
        .as_ref()
        .is_some_and(|p| p.transactions == 0 || p.deadlocks > p.transactions)
    {
        return Err(Reason::Undefined);
    }
    let mut counts = LockCounts::default();
    let mut facts = report.inspect(item, &mut counts)?;
    counts.production = report.production;
    facts.push(EvidenceFact {
        row: ROW.into(),
        item: item.into(),
        path: None,
        line: None,
        name: Some(report.store),
        text: Some(serde_json::to_string(&counts).map_err(|_error| Reason::UnknownForm)?),
        value: 0.0,
        unit: Some("counts".into()),
        base: None,
        tries: None,
    });
    Ok(facts)
}

#[cfg(test)]
mod tests;
