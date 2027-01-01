//! Exact totals from two settled stores. Keep amounts out of all evidence.
use super::{EvidenceFact, Reason, records};
use crate::config::declared::service_label;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    ready: bool,
    complete: bool,
    count: usize,
    seed: u64,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    fault: String,
    settle_ms: u32,
    stores: [(String, String); 2],
    control: Run,
    trial: Run,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    id: String,
    reset: bool,
    settled: bool,
    elapsed_ms: u32,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    triggered: Option<String>,
    values: [Option<Vec<Option<i64>>>; 2],
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PairedTotals {
    pub(crate) stores: [(String, String); 2],
    pub(crate) settle_ms: u32,
    pub(crate) mismatch: Option<bool>,
    pub(crate) previous: Vec<Option<bool>>,
}

impl Run {
    fn differs(&self, interval: u32, fault: Option<&str>) -> Option<bool> {
        if !self.reset
            || !self.settled
            || self.elapsed_ms != interval
            || self.triggered.as_deref() != fault
        {
            return None;
        }
        let sum = |index: usize| {
            self.values[index]
                .as_ref()?
                .iter()
                .map(|n| n.map(i128::from))
                .sum::<Option<i128>>()
        };
        Some(sum(0)? != sum(1)?)
    }
}

impl Entry {
    fn mismatch(&self) -> Option<bool> {
        if self.control.differs(self.settle_ms, None)? {
            return None;
        }
        self.trial.differs(self.settle_ms, Some(&self.fault))
    }
}

impl Snapshot {
    fn inventory(&self, seed: u64) -> Result<BTreeMap<String, &Entry>, Reason> {
        if !self.complete || !self.ready || self.count != self.entries.len() || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        if self.seed != seed {
            return Err(Reason::UnclearLink);
        }
        let mut ids = BTreeSet::new();
        let mut entries = BTreeMap::new();
        for entry in &self.entries {
            if !service_label(&entry.name)
                || !service_label(&entry.fault)
                || entry.settle_ms == 0
                || entry.stores[0].0 == entry.stores[1].0
                || entry.stores.iter().any(|(name, digest)| {
                    !service_label(name)
                        || digest.len() != 64
                        || !digest.bytes().all(|c| c.is_ascii_hexdigit())
                })
            {
                return Err(Reason::UnknownForm);
            }
            for run in [&entry.control, &entry.trial] {
                if !records::label(&run.id) || !ids.insert(&run.id) {
                    return Err(Reason::UnclearLink);
                }
            }
            let name = format!("{} / {}", entry.name, entry.fault);
            if entries.insert(name, entry).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(entries)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, earlier) = records::snapshots::<Snapshot>(text, tree, bases, |run| &run.revision)?;
    let now = head.inventory(head.seed)?;
    let history = earlier
        .iter()
        .map(|s| s.inventory(head.seed))
        .collect::<Result<Vec<_>, _>>()?;
    if history.iter().any(|old| !now.keys().eq(old.keys())) {
        return Err(Reason::NoBaseReport);
    }
    let mut facts = Vec::new();
    for (name, entry) in now {
        let mut previous = Vec::new();
        for base in &history {
            let old = base.get(&name).ok_or(Reason::NoBaseReport)?;
            if old.stores != entry.stores || old.settle_ms != entry.settle_ms {
                return Err(Reason::UnclearLink);
            }
            previous.push(old.mismatch());
        }
        let mismatch = entry.mismatch();
        let observation = PairedTotals {
            stores: entry.stores.clone(),
            settle_ms: entry.settle_ms,
            mismatch,
            previous,
        };
        facts.push(EvidenceFact {
            row: "cross-service-rule".into(),
            item: item.into(),
            name: Some(name),
            path: None,
            line: None,
            unit: None,
            value: f64::from(u8::from(mismatch == Some(true))),
            base: match observation.previous.as_slice() {
                [Some(value)] => Some(f64::from(u8::from(*value))),
                _ => None,
            },
            tries: None,
            text: Some(serde_json::to_string(&observation).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}
