//! A round is usable only after all workers return and the rule is checked.
use super::{EvidenceFact, Reason, records};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    complete: bool,
    count: usize,
    seed: u32,
    workers: u32,
    rounds: usize,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    operation: String,
    store: String,
    name: String,
    path: String,
    line: u32,
    query_hash: String,
    control: Vec<[u32; 2]>,
    actual: Vec<[u32; 2]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConcurrentRuns {
    pub(crate) query_hash: String,
    pub(crate) workers: u32,
    pub(crate) rounds: usize,
    pub(crate) detected: usize,
    pub(crate) violations: usize,
    pub(crate) prior: Vec<bool>,
}

struct Observed<'a> {
    entry: &'a Entry,
    detected: usize,
    violations: usize,
}

impl Snapshot {
    fn violations(&self, attempts: &[[u32; 2]]) -> Result<usize, Reason> {
        if attempts.len() != self.rounds
            || attempts
                .iter()
                .any(|[done, failed]| *done != self.workers || *failed > 1)
        {
            return Err(Reason::ReportCut);
        }
        Ok(attempts.iter().filter(|[_, failed]| *failed == 1).count())
    }

    fn observe(&self) -> Result<BTreeMap<String, Observed<'_>>, Reason> {
        if !self.complete
            || self.count != self.entries.len()
            || self.count == 0
            || self.workers < 2
            || self.rounds == 0
        {
            return Err(Reason::ReportCut);
        }
        let mut results = BTreeMap::new();
        for entry in &self.entries {
            if entry.line == 0
                || entry.path.len() > 4096
                || !records::valid_target(&entry.name, &entry.path)
                || !records::label(&entry.store)
                || !records::label(&entry.operation)
                || entry.query_hash.len() != 64
                || !entry.query_hash.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(Reason::UnknownForm);
            }
            let name = format!("{} / {}", entry.store, entry.name);
            let detected = self.violations(&entry.control)?;
            if detected == 0 {
                return Err(Reason::ProbeFailed);
            }
            let violations = self.violations(&entry.actual)?;
            if results
                .insert(
                    name,
                    Observed {
                        entry,
                        detected,
                        violations,
                    },
                )
                .is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(results)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, previous) = super::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    let records = head.observe()?;
    let mut history = Vec::new();
    for old in &previous {
        if old.seed != head.seed
            || old.workers != head.workers
            || old.rounds != head.rounds
            || old.count != head.count
        {
            return Err(Reason::UnclearLink);
        }
        history.push(old.observe()?);
    }
    let mut facts = Vec::new();
    for (name, result) in records {
        let entry = result.entry;
        let mut prior = Vec::new();
        for snapshot in &history {
            let before = snapshot.get(&name).ok_or(Reason::NoBaseReport)?;
            if before.entry.query_hash != entry.query_hash
                || before.entry.operation != entry.operation
            {
                return Err(Reason::UnclearLink);
            }
            prior.push(before.violations != 0);
        }
        let data = ConcurrentRuns {
            query_hash: entry.query_hash.clone(),
            workers: head.workers,
            rounds: head.rounds,
            detected: result.detected,
            violations: result.violations,
            prior,
        };
        facts.push(EvidenceFact {
            row: "business-rule-under-parallel".into(),
            item: item.into(),
            name: Some(name),
            path: Some(entry.path.clone()),
            line: Some(entry.line),
            value: f64::from(u8::from(result.violations > 0)),
            base: match data.prior.as_slice() {
                [failed] => Some(f64::from(u8::from(*failed))),
                _ => None,
            },
            unit: None,
            tries: None,
            text: Some(serde_json::to_string(&data).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
