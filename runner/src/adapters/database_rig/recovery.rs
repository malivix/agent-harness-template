//! Recorded poll windows and a verified restore on a fresh instance.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report<T> {
    format: u32,
    producer: String,
    version: String,
    revision: String,
    complete: bool,
    store: String,
    run: T,
}

struct Reading {
    unit: &'static str,
    low: u64,
    high: u64,
    target: u64,
}

impl Reading {
    fn exact(unit: &'static str, value: u64, target: u64) -> Self {
        Self {
            unit,
            low: value,
            high: value,
            target,
        }
    }
    fn fact(&self, row: &str, store: &str, item: &str) -> Result<EvidenceFact, Reason> {
        if self.high > 9_007_199_254_740_991 {
            return Err(Reason::TooLarge);
        }
        let text = serde_json::to_string(&[self.low, self.high, self.target])
            .map_err(|_error| Reason::UnknownForm)?;
        Ok(EvidenceFact {
            row: row.into(),
            item: item.into(),
            path: None,
            line: None,
            name: Some(format!("{store} {}", self.unit)),
            text: Some(text),
            unit: Some(self.unit.into()),
            tries: None,
            base: None,
            value: self
                .high
                .to_string()
                .parse()
                .map_err(|_error| Reason::UnknownForm)?,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lag {
    replicas: Vec<String>,
    limit_ms: u64,
    count: usize,
    samples: Vec<Sample>,
}

type Poll = (u64, u64, bool);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sample {
    marker: u64,
    polls: Vec<(String, Vec<Poll>)>,
}

fn window(polls: &[Poll]) -> Result<(u64, u64), Reason> {
    let Some((&(start, end, true), misses)) = polls.split_last() else {
        return Err(Reason::ReportCut);
    };
    let (mut lower, mut previous) = (0, 0);
    for &(from, to, seen) in misses {
        if seen || from < previous || to < from {
            return Err(Reason::UnclearLink);
        }
        // A negative observation happened somewhere during this call.
        lower = from;
        previous = to;
    }
    if start < previous || end < start {
        return Err(Reason::UnclearLink);
    }
    Ok((lower, end))
}

impl Sample {
    fn convergence(&self, replicas: &BTreeSet<&str>) -> Result<(u64, u64), Reason> {
        let mut missing = replicas.clone();
        let (mut low, mut high) = (0, 0);
        for (replica, polls) in &self.polls {
            if !missing.remove(replica.as_str()) {
                return Err(Reason::UnclearLink);
            }
            let (last_absent, confirmed) = window(polls)?;
            low = low.max(last_absent);
            high = high.max(confirmed);
        }
        if !missing.is_empty() {
            return Err(Reason::ReportCut);
        }
        Ok((low, high))
    }
}

impl Lag {
    fn readings(&self) -> Result<Vec<Reading>, Reason> {
        if self.count == 0 || self.samples.len() != self.count || self.replicas.is_empty() {
            return Err(Reason::ReportCut);
        }
        let mut replicas = BTreeSet::new();
        for label in &self.replicas {
            if !records::label(label) || !replicas.insert(label.as_str()) {
                return Err(Reason::UnclearLink);
            }
        }
        let mut markers = BTreeSet::new();
        let mut low = Vec::new();
        let mut high = Vec::new();
        for sample in &self.samples {
            if !markers.insert(sample.marker) {
                return Err(Reason::UnclearLink);
            }
            let (a, b) = sample.convergence(&replicas)?;
            low.push(a);
            high.push(b);
        }
        let target = self.limit_ms;
        let mut readings = vec![Reading {
            unit: "maximum ms",
            low: *low.iter().max().ok_or(Reason::Undefined)?,
            high: *high.iter().max().ok_or(Reason::Undefined)?,
            target,
        }];
        // Same minimum support as the service latency P99. Rank each end
        // independently because slow polls can change the order.
        if self.count >= 299 {
            let rank = self.count - self.count / 100 - 1;
            readings.push(Reading {
                unit: "p99 ms",
                low: *low.select_nth_unstable(rank).1,
                high: *high.select_nth_unstable(rank).1,
                target,
            });
        }
        Ok(readings)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    incident_ms: u64,
    backups_ms: Vec<u64>,
    selected_ms: u64,
    empty: bool,
    duration_ms: u64,
    time_limit_ms: u64,
    age_limit_ms: u64,
    expected: Vec<Table>,
    restored: Vec<Table>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Table {
    name: String,
    rows: u64,
    digest: String,
    newest_ms: Option<u64>,
}

fn manifest(tables: &[Table]) -> Result<BTreeMap<&str, &Table>, Reason> {
    let mut result = BTreeMap::new();
    for table in tables {
        if !records::label(&table.name)
            || table.digest.len() != 64
            || !table
                .digest
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            || (table.rows == 0) != table.newest_ms.is_none()
            || result.insert(table.name.as_str(), table).is_some()
        {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(result)
}

impl Restore {
    fn readings(&self) -> Result<Vec<Reading>, Reason> {
        let backups: BTreeSet<_> = self.backups_ms.iter().copied().collect();
        if !self.empty
            || backups.len() != self.backups_ms.len()
            || backups.range(..=self.incident_ms).next_back() != Some(&self.selected_ms)
        {
            return Err(Reason::UnclearLink);
        }
        let mut expected = manifest(&self.expected)?;
        if expected.is_empty() {
            return Err(Reason::Undefined);
        }
        let newest = expected.values().filter_map(|t| t.newest_ms).max();
        if newest.is_some_and(|stamp| stamp > self.selected_ms) {
            return Err(Reason::UnclearLink);
        }
        let mut differences = 0;
        for (name, table) in manifest(&self.restored)? {
            if expected.remove(name) != Some(table) {
                differences += 1;
            }
        }
        differences += expected.len();
        if differences > 0 {
            return Ok(vec![Reading::exact(
                "mismatched tables",
                differences as u64,
                0,
            )]);
        }
        let mut results = vec![Reading::exact(
            "restore ms",
            self.duration_ms,
            self.time_limit_ms,
        )];
        if let Some(stamp) = newest {
            results.push(Reading::exact(
                "age ms",
                self.incident_ms - stamp,
                self.age_limit_ms,
            ));
        }
        Ok(results)
    }
}

fn parse<T: serde::de::DeserializeOwned>(text: &str, tree: &str) -> Result<(String, T), Reason> {
    let report: Report<T> = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    super::validate(
        report.format,
        &report.producer,
        &report.version,
        &report.revision,
        tree,
    )?;
    if !report.complete || !records::label(&report.store) {
        return Err(Reason::ReportCut);
    }
    Ok((report.store, report.run))
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
) -> Result<Vec<EvidenceFact>, Reason> {
    let (store, values) = if row == "replication-lag" {
        let (store, run) = parse::<Lag>(text, tree)?;
        (store, run.readings()?)
    } else {
        let (store, run) = parse::<Restore>(text, tree)?;
        (store, run.readings()?)
    };
    values
        .iter()
        .map(|value| value.fact(row, &store, item))
        .collect()
}

#[cfg(test)]
mod tests;
