//! Probabilistic quorum estimates under explicit sampling assumptions.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats};
use crate::fixture::Random;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delays {
    deadline_ms: u32,
    goal_ppm: u32,
    seed: u64,
    samples: u32,
    deliveries_ms: Vec<Vec<u32>>,
}

impl Delays {
    fn simulate(&self, head: &Self, n: u32, r: u32) -> Result<Metric, Reason> {
        if self.deadline_ms != head.deadline_ms
            || self.goal_ppm != head.goal_ppm
            || self.seed != head.seed
            || self.samples != head.samples
            || self.deadline_ms == 0
            || !(1..=1_000_000).contains(&self.goal_ppm)
            || !(1..=100_000).contains(&self.samples)
            || self.deliveries_ms.is_empty()
            || self.deliveries_ms.iter().any(|row| row.len() != n as usize)
        {
            return Err(Reason::UnclearLink);
        }
        let mut random = Random::new(self.seed);
        let mut order = (0..n as usize).collect::<Vec<_>>();
        let mut timely = 0u32;
        for _ in 0..self.samples {
            let row = random.pick(&self.deliveries_ms).ok_or(Reason::ReportCut)?;
            for i in 0..r {
                order.swap(i as usize, (i + random.below(n - i)) as usize);
            }
            if order[..r as usize]
                .iter()
                .any(|&i| row[i] <= self.deadline_ms)
            {
                timely += 1;
            }
        }
        let p = f64::from(timely) / f64::from(self.samples);
        let se = (p * (1.0 - p) / f64::from(self.samples)).sqrt();
        let outside =
            u64::from(timely) * 1_000_000 < u64::from(self.samples) * u64::from(self.goal_ppm);
        Ok(Metric {
            label: format!("within {} ms", self.deadline_ms),
            value: Some(p),
            beyond: Some(outside),
            detail: format!(
                "{timely} of {} simulated reads saw the write. Monte Carlo standard error {se:.5} conditional on {} measured write traces, seed {}. Goal {} per million.",
                self.samples,
                self.deliveries_ms.len(),
                self.seed,
                self.goal_ppm
            ),
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Quorum {
    replicas: u32,
    read: u32,
    write: u32,
    versions: u32,
    goal_ppm: u32,
    uniform: bool,
    repair: bool,
    time: Option<Delays>,
}
impl Observation for Quorum {
    fn summarize(&self, head: &Self, _duration: u32, _row: &str) -> Result<Stats, Reason> {
        let (n, r, w, k) = (self.replicas, self.read, self.write, self.versions);
        if !self.uniform
            || self.repair
            || !(1..=64).contains(&n)
            || !(1..=n).contains(&r)
            || !(1..=n).contains(&w)
            || !(1..=1_000_000).contains(&k)
            || !(1..=1_000_000).contains(&self.goal_ppm)
            || self.goal_ppm != head.goal_ppm
            || k != head.versions
        {
            return Err(Reason::UnclearLink);
        }
        let miss = if r + w > n {
            0.0
        } else {
            (0..r)
                .map(|i| f64::from(n - w - i) / f64::from(n - i))
                .product::<f64>()
        };
        let within = 1.0 - miss.powi(i32::try_from(k).map_err(|_error| Reason::TooLarge)?);
        let mut metrics = vec![Metric {
            label: format!("within {k} versions"),
            value: Some(within),
            beyond: Some(if self.goal_ppm == 1_000_000 {
                r + w <= n
            } else {
                within * 1e6 < f64::from(self.goal_ppm)
            }),
            detail: format!(
                "Random independent quorums without repair. Quorum {n}, read {r}, write {w}. Goal {} per million.",
                self.goal_ppm
            ),
        }];
        match (&self.time, &head.time) {
            (Some(trace), Some(now)) => metrics.push(trace.simulate(now, n, r)?),
            (None, None) => {}
            _ => return Err(Reason::UnclearLink),
        }
        Ok(Stats {
            counts: BTreeMap::from([
                ("replicas", n),
                ("read", r),
                ("write", w),
                ("versions", k),
                ("goal_ppm", self.goal_ppm),
            ]),
            metrics,
        })
    }
}
