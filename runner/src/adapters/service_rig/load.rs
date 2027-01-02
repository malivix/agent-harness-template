//! A regular open arrival stream. Only completed test recordings are useful.
use super::{EvidenceFact, Reason, records};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
mod ranks;
mod readings;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    version: String,
    complete: bool,
    operation: String,
    host: String,
    build: String,
    seed: u64,
    count: u32,
    period_us: u32,
    window_us: u32,
    dispatch_limit_us: u32,
    p95_us: Option<u32>,
    p99_us: Option<u32>,
    minimum_per_s: Option<u32>,
    head: Series,
    bases: Vec<Series>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Series {
    revision: String,
    runs: Vec<Run>,
}

// Index, dispatch delay, queue time after dispatch, elapsed from due, valid answer.
type Event = (u32, u32, u32, u32, bool);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    pair: u32,
    complete: bool,
    events: Vec<Event>,
    flow: Option<Flow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Flow {
    steady: bool,
    window_us: u32,
    active_us: u64,
    finished: u32,
}

struct Observation {
    p95: Option<[f64; 3]>,
    p99: Option<[f64; 3]>,
    valid: u32,
    flow: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Statistic {
    pub(crate) samples: u32,
    pub(crate) runs: usize,
    pub(crate) range: Option<[f64; 2]>,
    pub(crate) target: Option<u32>,
    pub(crate) paired: Vec<[f64; 2]>,
    pub(crate) window_us: u32,
    pub(crate) seed: u64,
}

impl Report {
    fn observe(&self, run: &Run) -> Result<Observation, Reason> {
        if !run.complete || run.events.len() != self.count as usize || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        let mut seen = vec![false; run.events.len()];
        let mut delays = ranks::Histogram::default();
        let (mut valid, mut completed, mut elapsed) = (0, 0, 0_u64);
        for &(id, dispatch, queue, total, ok) in &run.events {
            let present = seen.get_mut(id as usize).ok_or(Reason::UnclearLink)?;
            if *present
                || dispatch > self.dispatch_limit_us
                || dispatch > total
                || queue > total - dispatch
            {
                return Err(Reason::UnclearLink);
            }
            *present = true;
            let due = u64::from(id) * u64::from(self.period_us);
            if due >= u64::from(self.window_us) {
                return Err(Reason::ReportCut);
            }
            delays.record(total);
            if due + u64::from(total) < u64::from(self.window_us) {
                completed += 1;
                valid += u32::from(ok);
                // The user waits from the due time. The concurrency meter
                // sees only admitted work, including time in the queue.
                elapsed += u64::from(total - dispatch);
            }
        }
        let flow = run
            .flow
            .as_ref()
            .map(|meter| {
                if !meter.steady
                    || meter.window_us != self.window_us
                    || meter.finished != completed
                    || completed != self.count
                    || elapsed == 0
                {
                    return Err(Reason::Undefined);
                }
                // Same closed cohort and interval. Dividing the two time integrals
                // cancels the observation window and the number of completions.
                let number = |x: u64| {
                    crate::engine::answer::Amount::Count(x)
                        .as_number()
                        .ok_or(Reason::TooLarge)
                };
                Ok(number(meter.active_us)? / number(elapsed)?)
            })
            .transpose()?;
        Ok(Observation {
            p95: delays.percentile(95),
            p99: delays.percentile(99),
            valid,
            flow,
        })
    }

    fn series(&self, data: &Series) -> Result<Vec<Observation>, Reason> {
        let mut runs = BTreeMap::new();
        for run in &data.runs {
            if run.pair == 0
                || run.pair as usize > data.runs.len()
                || runs.insert(run.pair, self.observe(run)?).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        if runs.is_empty()
            || runs
                .values()
                .any(|obs| obs.flow.is_some() != data.runs[0].flow.is_some())
        {
            return Err(Reason::ReportCut);
        }
        Ok(runs.into_values().collect())
    }

    fn history(&self, bases: &[String]) -> Result<Vec<Vec<Observation>>, Reason> {
        if self.bases.is_empty() {
            return Ok(Vec::new());
        }
        if bases.len() != self.bases.len() || bases.len() > 4 {
            return Err(Reason::NoBaseReport);
        }
        let mut prior = BTreeMap::new();
        for series in &self.bases {
            if series.revision.is_empty()
                || series.runs.len() != self.head.runs.len()
                || prior.insert(&series.revision, series).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        bases
            .iter()
            .map(|id| self.series(prior.remove(id).ok_or(Reason::OtherTree)?))
            .collect()
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    records::validate(
        report.format,
        &report.producer,
        &report.version,
        &report.head.revision,
        tree,
    )?;
    if !report.complete
        || report.period_us == 0
        || ![&report.operation, &report.host, &report.build]
            .iter()
            .all(|s| records::label(s))
    {
        return Err(Reason::ReportCut);
    }
    let head = report.series(&report.head)?;
    let history = report.history(bases)?;
    if history
        .iter()
        .any(|prior| prior[0].flow.is_some() != head[0].flow.is_some())
    {
        return Err(Reason::UnclearLink);
    }
    report.facts(row, item, &head, &history)
}

#[cfg(test)]
mod tests;
