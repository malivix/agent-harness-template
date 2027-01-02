//! Match transitions reported by an offline rule test to distinct real events.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats, median, records};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct RuleReplay {
    rule: String,
    tested: bool,
    events: Vec<[u32; 2]>,
    alerts: Vec<[u32; 2]>,
}

fn ordered(spans: &[[u32; 2]], duration: u32) -> Result<Vec<[u32; 2]>, Reason> {
    if spans.len() > 65536 {
        return Err(Reason::TooLarge);
    }
    let mut sorted = spans.to_vec();
    sorted.sort_unstable();
    let mut last = 0;
    for &[start, end] in &sorted {
        if start < last || end <= start || end > duration {
            return Err(Reason::UnknownForm);
        }
        last = end;
    }
    Ok(sorted)
}

impl Observation for RuleReplay {
    fn summarize(&self, head: &Self, duration: u32, _row: &str) -> Result<Stats, Reason> {
        if !self.tested || !records::label(&self.rule) || self.rule != head.rule {
            return Err(Reason::UnclearLink);
        }
        let events = ordered(&self.events, duration)?;
        let alerts = ordered(&self.alerts, duration)?;
        let mut available = alerts.iter().peekable();
        let mut detection = Vec::new();
        let mut reset = Vec::new();
        for [start, end] in &events {
            while available.next_if(|row| row[0] < *start).is_some() {}
            if let Some([at, until]) = available.next_if(|row| row[0] < *end) {
                detection.push(at - start);
                reset.push(until.saturating_sub(*end));
            }
        }
        detection.sort_unstable();
        reset.sort_unstable();
        let count = |n| u32::try_from(n).map_err(|_error| Reason::TooLarge);
        let matched = count(detection.len())?;
        let fired = count(alerts.len())?;
        let incidents = count(events.len())?;
        let counts = BTreeMap::from([
            ("matched", matched),
            ("alerts", fired),
            ("events", incidents),
        ]);
        let share = |n| (n > 0).then(|| f64::from(matched) / f64::from(n));
        let make = |metric: &str, value: Option<f64>, explanation: &str| Metric {
            label: format!("{} {metric} / {duration} ms", self.rule),
            value,
            beyond: None,
            detail: format!(
                "{matched} matches for {fired} firings and {incidents} incidents. {explanation}"
            ),
        };
        Ok(Stats {
            counts,
            metrics: vec![
                make(
                    "precision",
                    share(fired),
                    "Share of alerts that first matched a distinct incident.",
                ),
                make(
                    "recall",
                    share(incidents),
                    "Share of incidents with a firing inside the event.",
                ),
                make(
                    "detection ms",
                    median(&detection),
                    "Median delay from incident start until the first firing.",
                ),
                make(
                    "reset ms",
                    median(&reset),
                    "Median delay after incident end until the matched alert cleared. Earlier resets count as zero.",
                ),
            ],
        })
    }
}
