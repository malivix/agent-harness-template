//! Compare like runs by pair, requiring the latency budget for a rate.
use super::{EvidenceFact, Observation, Reason, Report, Statistic, ranks};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Metric {
    P95,
    P99,
    Rate,
    Flow,
}

impl Metric {
    fn unit(self) -> &'static str {
        match self {
            Self::P95 => "p95 us",
            Self::P99 => "p99 us",
            Self::Rate => "per second",
            Self::Flow => "concurrency ratio",
        }
    }
    fn target(self, r: &Report) -> Option<u32> {
        match self {
            Self::P95 => r.p95_us,
            Self::P99 => r.p99_us,
            Self::Rate => r.minimum_per_s,
            Self::Flow => None,
        }
    }

    fn sample(self, r: &Report, obs: &Observation) -> Result<[f64; 3], Reason> {
        if self != Self::Flow && obs.flow.is_some_and(|ratio| !(0.9..=1.1).contains(&ratio)) {
            return Err(Reason::Undefined);
        }
        match self {
            Self::P95 => obs.p95.ok_or(Reason::TooFewValues),
            Self::P99 => obs.p99.ok_or(Reason::TooFewValues),
            Self::Rate => {
                if r.p95_us.is_none() && r.p99_us.is_none() {
                    return Err(Reason::NothingDeclared);
                }
                for metric in [Self::P95, Self::P99] {
                    if let Some(limit) = metric.target(r)
                        && metric.sample(r, obs)?[1] > f64::from(limit)
                    {
                        return Err(Reason::Undefined);
                    }
                }
                Ok([f64::from(obs.valid) * 1e6 / f64::from(r.window_us); 3])
            }
            Self::Flow => Ok([obs.flow.ok_or(Reason::NotRecorded)?; 3]),
        }
    }
}

impl Report {
    pub(super) fn facts(
        &self,
        row: &str,
        item: &str,
        head: &[Observation],
        history: &[Vec<Observation>],
    ) -> Result<Vec<EvidenceFact>, Reason> {
        let metrics: &[Metric] = match row {
            "latency-percentile" if self.count >= 299 => &[Metric::P95, Metric::P99],
            "latency-percentile" => &[Metric::P95],
            "throughput" => &[Metric::Rate],
            "littles-law-check" => &[Metric::Flow],
            _ => return Err(Reason::NotBuilt),
        };
        metrics
            .iter()
            .map(|&metric| {
                let samples = head
                    .iter()
                    .map(|obs| metric.sample(self, obs))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut values: Vec<_> = samples.iter().map(|x| x[1]).collect();
                let [low, value, high] = if metric == Metric::Flow {
                    let distance = |x: f64| (x - 1.0).abs();
                    let worst = values
                        .iter()
                        .max_by(|a, b| distance(**a).total_cmp(&distance(**b)))
                        .ok_or(Reason::Undefined)?;
                    [*worst; 3]
                } else if samples.len() == 1 {
                    samples[0]
                } else {
                    ranks::summary(&mut values)?
                };
                let target = metric.target(self);
                let mut paired = Vec::new();
                if metric != Metric::Flow && target.is_none() && samples.len() >= 5 {
                    for prior in history {
                        let mut differences = samples
                            .iter()
                            .zip(prior)
                            .map(|(s, prev)| Ok(s[1] - metric.sample(self, prev)?[1]))
                            .collect::<Result<Vec<_>, Reason>>()?;
                        let [a, _, b] = ranks::summary(&mut differences)?;
                        paired.push([a, b]);
                    }
                }
                let range = (metric != Metric::Flow
                    && (metric != Metric::Rate || samples.len() > 1))
                    .then_some([low, high]);
                let summary = Statistic {
                    samples: self.count,
                    runs: head.len(),
                    range,
                    target,
                    paired,
                    window_us: self.window_us,
                    seed: self.seed,
                };
                Ok(EvidenceFact {
                    row: row.into(),
                    item: item.into(),
                    unit: Some(metric.unit().into()),
                    name: Some(format!("{} {}", self.operation, metric.unit())),
                    text: Some(
                        serde_json::to_string(&summary).map_err(|_error| Reason::UnknownForm)?,
                    ),
                    path: None,
                    line: None,
                    value,
                    base: None,
                    tries: None,
                })
            })
            .collect()
    }
}
