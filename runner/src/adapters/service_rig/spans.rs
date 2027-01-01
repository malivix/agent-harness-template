//! Recorded logical links. Parent IDs are local to a single trace.
use super::{EvidenceFact, Reason, records};
use crate::config::declared::service_label;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
mod facts;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Entry,
    Client,
    Consumer,
}

// Trace ID, span ID, role, parent, caller, recipient, half-open time window.
#[derive(Deserialize)]
struct Span(
    u64,
    u64,
    Kind,
    Option<u64>,
    String,
    Option<String>,
    u64,
    u64,
);

type Edge = (String, String);
type Endpoints = Vec<(u64, bool)>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    complete: bool,
    full: bool,
    count: usize,
    workload: String,
    seed: u64,
    slow_us: u64,
    code: Option<Vec<Edge>>,
    spans: Vec<Span>,
}

#[derive(Default)]
struct Calls {
    // Separate siblings by trace and parent. A finish precedes a start at the same time.
    ends: BTreeMap<(u64, u64), Endpoints>,
    total: u32,
    slow: u32,
    detached: bool,
}

impl Calls {
    fn width(&self) -> Option<u32> {
        if self.detached || self.total == 0 {
            return None;
        }
        let mut widest = 0;
        for edges in self.ends.values() {
            let mut sorted = edges.clone();
            sorted.sort_unstable();
            let mut live = 0;
            for (_, starts) in sorted {
                if starts {
                    live += 1;
                } else {
                    live -= 1;
                }
                widest = widest.max(live);
            }
        }
        Some(widest)
    }
    fn chance(&self, width: u32) -> f64 {
        let q = f64::from(self.slow) / f64::from(self.total);
        if self.slow == 0 {
            return 0.0;
        }
        -((-q).ln_1p() * f64::from(width)).exp_m1()
    }
}

#[derive(Default)]
struct Link {
    total: u32,
    missing: u32,
    in_code: bool,
}

#[derive(Default)]
struct Analysis {
    callers: BTreeMap<String, Calls>,
    links: BTreeMap<Edge, Link>,
}

impl Snapshot {
    fn index(&self) -> Result<HashMap<(u64, u64), &Span>, Reason> {
        if !self.complete || !self.full || self.count != self.spans.len() || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        let mut by_id = HashMap::new();
        for s @ Span(trace, id, role, parent, from, to, start, end) in &self.spans {
            if !service_label(from) || start >= end || by_id.insert((*trace, *id), s).is_some() {
                return Err(Reason::UnclearLink);
            }
            if *role == Kind::Entry {
                if parent.is_some() || to.is_some() {
                    return Err(Reason::UnclearLink);
                }
            } else if !to.as_deref().is_some_and(service_label) {
                return Err(Reason::UnknownForm);
            }
        }
        Ok(by_id)
    }

    fn analyze(&self, row: &str) -> Result<Analysis, Reason> {
        let index = self.index()?;
        let mut result = Analysis::default();
        for Span(trace, _, kind, parent, from, to, start, end) in &self.spans {
            let Some(dest) = to else {
                continue;
            };
            let previous = parent.and_then(|id| index.get(&(*trace, id)).copied());
            if let Some(p) = previous {
                let matches = match kind {
                    Kind::Client => {
                        p.2 == Kind::Entry && p.4 == *from && p.6 <= *start && p.7 >= *end
                    }
                    Kind::Consumer => p.2 == Kind::Client && p.4 == *from && p.5 == *to,
                    Kind::Entry => false,
                };
                if !matches {
                    return Err(Reason::UnclearLink);
                }
            }
            let link = result
                .links
                .entry((from.clone(), dest.clone()))
                .or_default();
            link.total += 1;
            link.missing += u32::from(previous.is_none());
            if *kind == Kind::Client {
                let calls = result.callers.entry(from.clone()).or_default();
                calls.total += 1;
                calls.slow += u32::from(end - start > self.slow_us);
                if let Some(p) = previous {
                    calls
                        .ends
                        .entry((*trace, p.1))
                        .or_default()
                        .extend([(*start, true), (*end, false)]);
                } else {
                    calls.detached = true;
                }
            }
        }
        if row == "undeclared-service-links" {
            let code = self.code.as_ref().ok_or(Reason::NotRecorded)?;
            for edge in code {
                if !service_label(&edge.0) || !service_label(&edge.1) {
                    return Err(Reason::UnclearLink);
                }
                result.links.entry(edge.clone()).or_default().in_code = true;
            }
        }
        Ok(result)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) enum TraceObservation {
    Tail {
        width: u32,
        slow: u32,
        total: u32,
        prior: Vec<Option<f64>>,
    },
    MissingParent,
    Parents {
        missing: u32,
        total: u32,
        prior: Vec<bool>,
    },
    Edge {
        from: String,
        to: String,
        in_code: bool,
        traced: bool,
        prior: Vec<bool>,
    },
    Inventory,
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, previous) = records::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    if !records::label(&head.workload)
        || previous.iter().any(|s| {
            s.workload != head.workload || s.seed != head.seed || s.slow_us != head.slow_us
        })
    {
        return Err(Reason::UnclearLink);
    }
    let history = previous
        .iter()
        .map(|s| s.analyze(row))
        .collect::<Result<Vec<_>, _>>()?;
    let analysis = head.analyze(row)?;
    analysis.facts(row, item, &history)
}
