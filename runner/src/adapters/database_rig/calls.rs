//! Driver counters from paired, independently reset copies of one read.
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
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    path: String,
    line: u32,
    channel: Channel,
    page_limit: u32,
    batch: bool,
    runs: [Run; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Channel {
    Sql,
    Service,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Run {
    size: u32,
    returned: u32,
    complete: bool,
    calls: u32,
}

/// The two counts and both sizes remain visible in the profile.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DriverCounts {
    pub(crate) sizes: [u32; 2],
    pub(crate) counts: [u32; 2],
    pub(crate) previous: Vec<Option<[u32; 2]>>,
    pub(crate) batch: bool,
}

impl DriverCounts {
    pub(crate) fn slope(&self, counts: [u32; 2]) -> Result<f64, Reason> {
        let [small, large] = self.sizes;
        if small == 0 || large <= small {
            return Err(Reason::Undefined);
        }
        Ok((f64::from(counts[1]) - f64::from(counts[0])) / f64::from(large - small))
    }
}

impl Snapshot {
    fn inventory(&self) -> Result<BTreeMap<&str, &Entry>, Reason> {
        if self.entries.len() != self.count || !self.complete {
            return Err(Reason::ReportCut);
        }
        let mut map = BTreeMap::new();
        for entry in &self.entries {
            if entry.line == 0
                || entry.path.len() > 4096
                || !records::valid_target(&entry.name, &entry.path)
                || map.insert(entry.name.as_str(), entry).is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if entry.runs[0].size == 0 || entry.runs[0].size >= entry.runs[1].size {
                return Err(Reason::Undefined);
            }
            for run in entry.runs {
                if !run.complete || run.returned != run.size || run.size >= entry.page_limit {
                    return Err(Reason::ReportCut);
                }
            }
        }
        Ok(map)
    }
}

impl Entry {
    fn counts(&self, history: &[BTreeMap<&str, &Entry>]) -> Result<DriverCounts, Reason> {
        let sizes = self.runs.map(|r| r.size);
        let mut previous = Vec::new();
        for old in history {
            let Some(entry) = old.get(self.name.as_str()) else {
                previous.push(None);
                continue;
            };
            if entry.channel != self.channel
                || entry.page_limit != self.page_limit
                || entry.runs.map(|r| r.size) != sizes
            {
                return Err(Reason::UnclearLink);
            }
            previous.push(Some(entry.runs.map(|r| r.calls)));
        }
        Ok(DriverCounts {
            sizes,
            counts: self.runs.map(|r| r.calls),
            previous,
            batch: self.batch,
        })
    }

    fn fact(&self, item: &str, counts: &DriverCounts) -> Result<EvidenceFact, Reason> {
        let unit = match self.channel {
            Channel::Sql => "SQL statements",
            Channel::Service => "service calls",
        };
        let base = match counts.previous.as_slice() {
            [Some(old)] => Some(counts.slope(*old)?),
            _ => None,
        };
        Ok(EvidenceFact {
            row: "calls-per-item".into(),
            item: item.into(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(self.name.clone()),
            unit: Some(unit.into()),
            tries: None,
            value: counts.slope(counts.counts)?,
            base,
            text: Some(serde_json::to_string(counts).map_err(|_error| Reason::UnknownForm)?),
        })
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, previous) = super::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    if previous.iter().any(|old| old.seed != head.seed) {
        return Err(Reason::UnclearLink);
    }
    let history = previous
        .iter()
        .map(Snapshot::inventory)
        .collect::<Result<Vec<_>, _>>()?;
    head.inventory()?
        .values()
        .map(|entry| entry.fact(item, &entry.counts(&history)?))
        .collect()
}

#[cfg(test)]
mod tests;
