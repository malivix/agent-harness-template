//! Replay alternating measurements or fixed work at increasing processor counts.
use super::{EvidenceFact, Reason, records};
use crate::fixture::Random;
use serde::Deserialize;

const SAMPLES: usize = 4096;
const LIMIT: f64 = 1.05;

type Pair = (usize, String, u64, u64);
type Previous = (usize, u32, u64, u64);

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Load {
    Quiet,
    Shared,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    language: String,
    path: String,
    line: u32,
    revision: String,
    workload: String,
    settings: String,
    host: String,
    unit: String,
    warm: bool,
    load: Load,
    complete: bool,
    base: Option<String>,
    count: Option<usize>,
    pairs: Option<Vec<Pair>>,
    processors: Option<u32>,
    runs: Option<Vec<(u32, u64, u64)>>,
    history: Option<Vec<Previous>>,
}

fn duration(ns: u64) -> Result<f64, Reason> {
    if ns == 0 {
        return Err(Reason::Undefined);
    }
    if ns >= 9_000_000_000_000_000 {
        return Err(Reason::TooLarge);
    }
    crate::engine::answer::Amount::Count(ns)
        .as_number()
        .ok_or(Reason::TooLarge)
}

struct Interval {
    low: f64,
    high: f64,
    mean: f64,
}

fn interval(ratios: &[f64]) -> Result<Interval, Reason> {
    let &first = ratios.first().ok_or(Reason::TooFewValues)?;
    if ratios.iter().all(|v| v.to_bits() == first.to_bits()) {
        return Ok(Interval {
            low: first,
            high: first,
            mean: first,
        });
    }
    let len = u32::try_from(ratios.len()).map_err(|_error| Reason::TooLarge)?;
    let logs: Vec<_> = ratios.iter().map(|x| x.ln()).collect();
    let mut random = Random::new(2_027_010_113);
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let mut sum = 0.0;
        for _ in 0..len {
            sum += logs[random.below(len) as usize];
        }
        samples.push((sum / f64::from(len)).exp());
    }
    samples.sort_unstable_by(f64::total_cmp);
    Ok(Interval {
        low: samples[102],
        high: samples[3993],
        mean: (logs.iter().sum::<f64>() / f64::from(len)).exp(),
    })
}

impl Report {
    fn validate(&self, tree: &str) -> Result<(), Reason> {
        if self.revision != tree || tree.is_empty() {
            return Err(Reason::OtherTree);
        }
        if !self.complete || !self.warm {
            return Err(Reason::ReportCut);
        }
        if matches!(self.load, Load::Shared) {
            return Err(Reason::SharedHost);
        }
        if self.format != 1
            || self.line == 0
            || self.unit != "ns"
            || !records::source(&self.path, &self.name, &self.language)
            || ![&self.settings, &self.workload, &self.host]
                .iter()
                .all(|s| records::label(s))
        {
            return Err(Reason::UnknownForm);
        }
        Ok(())
    }

    fn paired(&self, bases: &[String]) -> Result<(f64, String), Reason> {
        let [base] = bases else {
            return Err(Reason::NoBaseReport);
        };
        if base.is_empty() || self.base.as_ref() != Some(base) {
            return Err(Reason::OtherTree);
        }
        let pairs = self.pairs.as_deref().ok_or(Reason::NotReported)?;
        if self.processors.is_some() || self.runs.is_some() || self.history.is_some() {
            return Err(Reason::UnknownForm);
        }
        if self.count != Some(pairs.len()) || !(10..=40).contains(&pairs.len()) {
            return Err(Reason::ReportCut);
        }
        let mut ratios = Vec::new();
        let mut orders = [Vec::new(), Vec::new()];
        for (i, (id, order, before, after)) in pairs.iter().enumerate() {
            let slot = i % 2;
            if *id != i + 1 || order != ["AB", "BA"][slot] {
                return Err(Reason::ReportCut);
            }
            let ratio = duration(*after)? / duration(*before)?;
            ratios.push(ratio);
            orders[slot].push(ratio);
        }
        let ab = interval(&orders[0])?;
        let ba = interval(&orders[1])?;
        if (ab.low > LIMIT && ba.high <= LIMIT) || (ba.low > LIMIT && ab.high <= LIMIT) {
            return Err(Reason::OrderBias);
        }
        let result = interval(&ratios)?;
        let verdict = if result.low > LIMIT {
            "slower"
        } else if result.high <= LIMIT {
            "within"
        } else {
            "undecided"
        };
        let note = format!(
            "{} pairs, {verdict}. Ratio {:.9}, 95% interval {:.9} to {:.9}. Base first {:.9}, change first {:.9}",
            ratios.len(),
            result.mean,
            result.low,
            result.high,
            ab.mean,
            ba.mean
        );
        Ok((result.low, note))
    }
}

#[derive(Default)]
struct Fit {
    xx: f64,
    xy: f64,
    yy: f64,
    xt: f64,
    yt: f64,
}

impl Fit {
    fn add(&mut self, p: f64, target: f64) {
        let x = p - 1.0;
        let y = p * x;
        self.xx += x * x;
        self.xy += x * y;
        self.yy += y * y;
        self.xt += x * target;
        self.yt += y * target;
    }
    fn coefficients(&self) -> Result<(f64, f64), Reason> {
        let determinant = self.xx * self.yy - self.xy * self.xy;
        if determinant <= 0.0 {
            return Err(Reason::Undefined);
        }
        Ok((
            (self.xt * self.yy - self.yt * self.xy) / determinant,
            (self.yt * self.xx - self.xt * self.xy) / determinant,
        ))
    }
}

impl Report {
    fn scaling(&self) -> Result<(f64, String), Reason> {
        let runs = self.runs.as_deref().ok_or(Reason::NotReported)?;
        let [(1, work, first), rest @ ..] = runs else {
            return Err(Reason::ReportCut);
        };
        let capacity = self.processors.ok_or(Reason::NotReported)?;
        if self.base.is_some()
            || self.pairs.is_some()
            || self.count.is_some()
            || *work == 0
            || !(2..=10).contains(&rest.len())
        {
            return Err(Reason::UnknownForm);
        }
        let one = duration(*first)?;
        let mut fit = Fit::default();
        let mut last = 1;
        let mut speed = 1.0;
        let mut points = Vec::new();
        for &(processors, total, ns) in rest {
            if total != *work || processors != last * 2 || processors > capacity {
                return Err(Reason::UnclearLink);
            }
            last = processors;
            speed = one / duration(ns)?;
            let p = f64::from(processors);
            let target = p / speed - 1.0;
            fit.add(p, target);
            let share = target / (p - 1.0);
            points.push(format!(
                "{processors} processors, speedup {speed:.9}, e {share:.9}"
            ));
        }
        let (serial, coordination) = fit.coefficients()?;
        let history = self.trend(last, speed)?;
        let note = format!(
            "{}. Fit a {serial:.9}, b {coordination:.9}. A rising e can reflect overhead. {history}",
            points.join(". ")
        );
        Ok((speed, note))
    }

    fn trend(&self, last: u32, speed: f64) -> Result<String, Reason> {
        let history = self.history.as_deref().unwrap_or_default();
        if history.len() > 20 {
            return Err(Reason::UnknownForm);
        }
        let mut values = Vec::new();
        for (i, &(id, p, one, many)) in history.iter().enumerate() {
            if id != i + 1 || p != last {
                return Err(Reason::UnclearLink);
            }
            values.push(duration(one)? / duration(many)?);
        }
        if values.len() != 20 {
            return Ok("Fewer than 20 prior readings".into());
        }
        values.sort_unstable_by(f64::total_cmp);
        let median = values[9].midpoint(values[10]);
        Ok(format!(
            "Change from the median of 20 prior readings {:+.9}",
            speed - median
        ))
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    data.validate(tree)?;
    let (value, note) = if row == "paired-time-ratio" {
        data.paired(bases)?
    } else {
        data.scaling()?
    };
    Ok(vec![EvidenceFact {
        row: row.into(),
        item: item.into(),
        path: Some(data.path),
        line: Some(data.line),
        name: Some(data.name),
        value,
        base: None,
        unit: Some(
            if row == "paired-time-ratio" {
                "lower"
            } else {
                "speed"
            }
            .into(),
        ),
        tries: None,
        text: Some(note),
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_boundary_is_inclusive_and_two_point_samples_match_the_binomial() {
        assert_eq!(interval(&[1.05; 10]).unwrap().low, 1.05);
        let v = interval(&[1., 2., 1., 2., 1., 2., 1., 2., 1., 2.]).unwrap();
        assert!((v.low - 2_f64.powf(0.2)).abs() < 1e-10);
        assert!((v.high - 2_f64.powf(0.8)).abs() < 1e-10);
        assert!((v.mean - 2_f64.sqrt()).abs() < 1e-10);
    }

    #[test]
    fn serial_and_coordination_terms_are_separate() {
        let mut fit = Fit::default();
        for p in [2., 4., 8., 16.] {
            fit.add(p, (p - 1.) * (0.5 + 0.125 * p));
        }
        assert_eq!(fit.coefficients(), Ok((0.5, 0.125)));
    }
}
