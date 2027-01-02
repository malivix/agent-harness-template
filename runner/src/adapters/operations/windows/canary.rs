//! Sequential evidence for a fixed declared allocation. No rollout actions.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Arm {
    New,
    Old,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Canary {
    share_ppm: u32,
    prior: [u32; 2],
    constant: bool,
    requests: [u32; 2],
    failures: Vec<(u32, Arm)>,
}

struct Series {
    n: [u32; 2],
    first: u32,
    peak: f64,
    last: f64,
}

impl Canary {
    fn series(&self) -> Result<Series, Reason> {
        if self.failures.len() > 65536 {
            return Err(Reason::TooLarge);
        }
        let mut ids = BTreeSet::new();
        let shares = [self.share_ppm, 1_000_000 - self.share_ppm];
        let mut seen = [0u32; 2];
        let mut first = 0;
        let mut peak = 0.0_f64;
        let mut log_b = 0.0_f64;
        let mut correction = 0.0;
        for &(id, arm) in &self.failures {
            let i = usize::from(matches!(arm, Arm::Old));
            if !ids.insert(id) || seen[i] >= self.requests[i] {
                return Err(Reason::ReportCut);
            }
            // Gamma(x+1) / Gamma(x) = x. Update the beta ratio in log space.
            let total = self
                .prior
                .into_iter()
                .chain(seen)
                .map(f64::from)
                .sum::<f64>();
            let term = ((f64::from(self.prior[i]) + f64::from(seen[i])) * 1e6
                / (total * f64::from(shares[i])))
            .ln();
            let step = term - correction;
            let next = log_b + step;
            correction = (next - log_b) - step;
            log_b = next;
            seen[i] += 1;
            peak = peak.max(log_b);
            if first == 0 && log_b >= 20.0_f64.ln() {
                first = seen[0] + seen[1];
            }
        }
        Ok(Series {
            n: seen,
            first,
            peak,
            last: log_b,
        })
    }
}
/// Use the same scale on every revision. Never lose an earlier crossing to overflow.
pub(super) fn scale(now: &mut Stats, prior: &mut [Stats]) {
    let log = std::iter::once(&*now)
        .chain(prior.iter())
        .flat_map(|stats| &stats.metrics)
        .filter_map(|m| m.value)
        .any(|value| !value.exp().is_normal());
    for stats in std::iter::once(now).chain(prior.iter_mut()) {
        for metric in &mut stats.metrics {
            if log {
                metric.label = metric.label.replace(" evidence", " log evidence");
                metric.detail.push_str(
                    " Natural logarithm shown because a factor exceeds the numeric range.",
                );
            } else {
                metric.value = metric.value.map(f64::exp);
            }
        }
    }
}
impl Observation for Canary {
    fn summarize(&self, head: &Self, _duration: u32, _row: &str) -> Result<Stats, Reason> {
        if !self.constant
            || self.requests.contains(&0)
            || !(1..1_000_000).contains(&self.share_ppm)
            || self.prior.contains(&0)
            || self.prior != head.prior
            || self.share_ppm != head.share_ppm
        {
            return Err(Reason::UnclearLink);
        }
        let Series {
            n: [new, old],
            first,
            peak,
            last,
        } = self.series()?;
        let counts = BTreeMap::from([
            ("new_failures", new),
            ("old_failures", old),
            ("new_requests", self.requests[0]),
            ("old_requests", self.requests[1]),
            ("share_ppm", self.share_ppm),
            ("first_crossing", first),
        ]);
        let observed = format!(
            "New failures {new} and old failures {old}. Planned new traffic {} per million. Beta prior {:?}. Evidence can favor either direction.",
            self.share_ppm, self.prior
        );
        let event = if first == 0 {
            "Never reached 20.".into()
        } else {
            format!("First reached 20 at failure {first}.")
        };
        Ok(Stats {
            counts,
            metrics: vec![
                Metric {
                    label: "peak evidence".into(),
                    value: Some(peak),
                    beyond: Some(first > 0),
                    detail: format!("{observed} {event}"),
                },
                Metric {
                    label: "final evidence".into(),
                    value: Some(last),
                    beyond: None,
                    detail: observed,
                },
            ],
        })
    }
}
