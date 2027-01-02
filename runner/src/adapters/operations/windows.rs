//! Bound a complete observation before comparing the same service across revisions.
use super::{Deserialize, EvidenceFact, Reason, records};
use std::collections::BTreeMap;

mod counters;
mod incidents;
mod requests;
pub(super) use counters::{Cache, letters};
pub(super) use incidents::Availability;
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

pub(super) trait Observation: serde::de::DeserializeOwned {
    const ROW: &'static str;
    fn summarize(&self, head: &Self, duration: u32) -> Result<Stats, Reason>;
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
    fn check(&self, head: &Self) -> Result<Stats, Reason> {
        self.validate(head)?;
        let mut stats = self
            .observation
            .summarize(&head.observation, self.window_ms)?;
        stats.counts.insert("window_ms", self.window_ms);
        Ok(stats)
    }
}

pub(super) fn read<T: Observation>(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Snapshot<T>>(text, tree, bases, |w| &w.revision)?;
    let now = head.check(&head)?;
    let prior = old
        .iter()
        .map(|w| w.check(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let mut facts = Vec::new();
    for metric in now.metrics {
        let mut history = Vec::new();
        for earlier in &prior {
            let previous = earlier
                .metrics
                .iter()
                .find(|m| m.label == metric.label)
                .ok_or(Reason::UnclearLink)?;
            history.push(previous.value);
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
            row: T::ROW.into(),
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
