//! Bound a complete observation before comparing the same service across revisions.
use super::{Deserialize, EvidenceFact, Reason, records};
use std::collections::BTreeMap;

mod alerts;
mod canary;
mod checks;
mod counters;
mod deployments;
mod failures;
mod incidents;
pub(super) use failures::Exposure;
mod replicas;
mod requests;
pub(super) use alerts::RuleReplay;
pub(super) use canary::Canary;
pub(super) use checks::Checks;
pub(super) use counters::{Cache, letters};
pub(super) use deployments::Deployments;
pub(super) use incidents::Availability;
pub(super) use replicas::Quorum;
pub(super) use requests::{Burn, Responses};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot<T> {
    revision: String,
    complete: bool,
    service: String,
    window_ms: u32,
    observation: T,
}

pub(super) struct Stats {
    counts: BTreeMap<&'static str, u32>,
    metrics: Vec<Metric>,
}

struct Metric {
    label: String,
    value: Option<f64>,
    beyond: Option<bool>,
    detail: String,
}

fn seconds(duration: u32) -> Result<u32, Reason> {
    if !duration.is_multiple_of(1000) {
        return Err(Reason::UnknownForm);
    }
    Ok(duration / 1000)
}

fn median(sorted: &[u32]) -> Option<f64> {
    let mid = sorted.len() / 2;
    let right = f64::from(*sorted.get(mid)?);
    Some(if sorted.len().is_multiple_of(2) {
        f64::midpoint(f64::from(sorted[mid - 1]), right)
    } else {
        right
    })
}

fn percentile(sorted: &[u32], pct: usize) -> Option<f64> {
    let rank = sorted.len().checked_mul(pct)?.div_ceil(100);
    sorted.get(rank.checked_sub(1)?).copied().map(f64::from)
}

pub(super) trait Observation: serde::de::DeserializeOwned {
    fn summarize(&self, head: &Self, duration: u32, row: &str) -> Result<Stats, Reason>;
}

impl<T> Snapshot<T> {
    fn validate(&self, head: &Self) -> Result<(), Reason> {
        if !self.complete || self.window_ms == 0 {
            return Err(Reason::ReportCut);
        }
        if !records::label(&self.service)
            || self.service != head.service
            || self.window_ms != head.window_ms
        {
            return Err(Reason::UnclearLink);
        }
        Ok(())
    }
}

impl<T: Observation> Snapshot<T> {
    fn check(&self, head: &Self, row: &str) -> Result<Stats, Reason> {
        self.validate(head)?;
        let mut stats = self
            .observation
            .summarize(&head.observation, self.window_ms, row)?;
        stats.counts.insert("window_ms", self.window_ms);
        Ok(stats)
    }
}

pub(super) fn read<T: Observation>(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Snapshot<T>>(text, tree, bases, |w| &w.revision)?;
    let mut now = head.check(&head, row)?;
    let mut prior = old
        .iter()
        .map(|w| w.check(&head, row))
        .collect::<Result<Vec<_>, _>>()?;
    if row == "canary-evidence" {
        canary::scale(&mut now, &mut prior);
    }
    let mut facts = Vec::new();
    for metric in now.metrics {
        let mut history = Vec::new();
        for earlier in &prior {
            let previous = earlier
                .metrics
                .iter()
                .find(|m| m.label == metric.label)
                .ok_or(Reason::UnclearLink)?;
            // Wait percentiles from an unfinished set describe only the completed pushes.
            let incomplete = row == "ci-wait-time" && earlier.counts.get("pending") != Some(&0);
            history.push(if incomplete { None } else { previous.value });
        }
        let name = format!("{} / {}", head.service, metric.label);
        let payload = (
            &now.counts,
            metric.value.is_some(),
            metric.beyond,
            &metric.detail,
            &history,
        );
        facts.push(EvidenceFact {
            row: row.into(),
            item: item.into(),
            unit: None,
            name: Some(name),
            value: metric.value.unwrap_or_default(),
            base: match history.as_slice() {
                [one] => *one,
                _ => None,
            },
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
            line: None,
            path: None,
            tries: None,
        });
    }
    Ok(facts)
}
