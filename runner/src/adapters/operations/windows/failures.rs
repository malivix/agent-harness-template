//! Failure times use the same execution clock for each part of the series.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats, seconds};
mod models;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Exposure {
    times_s: Vec<u32>,
    clock: String,
    grouped: bool,
    model: String,
}

fn diagnostic(xs: &[u32]) -> Result<Option<(f64, f64)>, Reason> {
    let n = xs.len().saturating_sub(1);
    if n == 0 {
        return Ok(None);
    }
    let small = |i| {
        u32::try_from(i)
            .map(f64::from)
            .map_err(|_error| Reason::TooLarge)
    };
    let count = small(n)?;
    let mut values = Vec::with_capacity(n);
    for (i, pair) in xs.windows(2).enumerate() {
        let rate = small(i + 1)? / f64::from(pair[0]);
        values.push(-(-rate * f64::from(pair[1] - pair[0])).exp_m1());
    }
    values.sort_unstable_by(f64::total_cmp);
    let mut distance = 0.0_f64;
    for (i, u) in values.iter().enumerate() {
        distance = distance
            .max(small(i + 1)? / count - u)
            .max(u - small(i)? / count);
    }
    Ok(Some((distance, (-0.025_f64.ln() / (2.0 * count)).sqrt())))
}

impl Exposure {
    fn forecast(&self, end: u32, forecasts: u32) -> Result<Metric, Reason> {
        let fit = diagnostic(&self.times_s)?;
        let cutoff = fit.map_or(0.0, |(_, k)| k);
        Ok(Metric {
            label: format!("constant rate D / {end} s"),
            value: fit.map(|(d, _)| d),
            beyond: fit.map(|(d, k)| d > k),
            detail: format!(
                "{forecasts} constant-rate forecasts using earlier failures only. Approximate 5% reference {cutoff:.4}. Low power in small samples. A small distance cannot prove fit."
            ),
        })
    }

    fn check(&self, end: u32) -> Result<u32, Reason> {
        if self.clock != "execution" || !self.grouped || self.model != "constant_rate" {
            return Err(Reason::UnclearLink);
        }
        let xs = &self.times_s;
        if xs.len() > 4096 {
            return Err(Reason::TooLarge);
        }
        if xs.first() == Some(&0)
            || xs.last().is_some_and(|t| *t > end)
            || xs.windows(2).any(|p| p[0] >= p[1])
        {
            return Err(Reason::ReportCut);
        }
        u32::try_from(xs.len()).map_err(|_error| Reason::TooLarge)
    }
}

impl Observation for Exposure {
    fn summarize(&self, _head: &Self, duration: u32, row: &str) -> Result<Stats, Reason> {
        let end = seconds(duration)?;
        let r = self.check(end)?;
        let count = f64::from(r);
        let hours = f64::from(end) / 3600.0;
        let ticks = self.times_s.iter().copied().map(f64::from).sum::<f64>();
        let sum = ticks / f64::from(end);
        let average = sum / count.max(1.0);
        let forecasts = r.saturating_sub(1);
        let counts = BTreeMap::from([("failures", r), ("forecasts", forecasts)]);
        let make = |metric: &str, value: Option<f64>, beyond: Option<bool>, note: &str| Metric {
            label: format!("{metric} / {end} s"),
            value,
            beyond,
            detail: format!("{r} distinct failures over {end} seconds of execution. {note}"),
        };
        let metrics = match row {
            "laplace-trend" => {
                // Center in whole ticks before dividing. Rounding the mean first
                // can move an exact tie outside the two-sided reference.
                let z = (r >= 10).then(|| {
                    let span = count * f64::from(end);
                    (2.0 * ticks - span) * (3.0 * count).sqrt() / span
                });
                vec![make(
                    "Laplace z",
                    z,
                    None,
                    "A negative value suggests improvement. A positive value suggests deterioration.",
                )]
            }
            "exponential-growth-models" => {
                let left = models::remaining(count, average);
                let population = models::finite_population(count, sum);
                vec![
                    make(
                        "GO and basic Musa remaining",
                        left,
                        None,
                        "Expected failures remaining under an exponential curve on execution time.",
                    ),
                    make(
                        "JM remaining",
                        population,
                        None,
                        "Estimated faults remaining under perfect repairs with no new faults.",
                    ),
                ]
            }
            "log-power-growth-models" => {
                let y = self
                    .times_s
                    .iter()
                    .map(|t| f64::from(*t) / f64::from(end))
                    .collect::<Vec<_>>();
                let divisor = y.iter().map(|v| -v.ln()).sum::<f64>();
                let beta = (divisor > 0.0).then(|| count / divisor);
                let rate = models::logarithmic(&y, count, hours);
                vec![
                    make(
                        "Crow beta",
                        beta,
                        None,
                        "A power below one suggests declining failure intensity.",
                    ),
                    make(
                        "Crow per hour",
                        beta.map(|b| count * b / hours),
                        None,
                        "Power model intensity at the end of exposure.",
                    ),
                    make(
                        "MO per hour",
                        rate,
                        None,
                        "Logarithmic model intensity at the end of exposure.",
                    ),
                ]
            }
            "forecast-quality" => vec![self.forecast(end, forecasts)?],
            _ => return Err(Reason::UnknownForm),
        };
        Ok(Stats { counts, metrics })
    }
}
