//! Open arrivals at normal, double and restored demand, grouped by due time.
use super::{EvidenceFact, Reason, records};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Load {
    operation: String,
    host: String,
    build: String,
    seed: u64,
    count: u32,
    period_us: u32,
    deadline_us: u32,
    dispatch_limit_us: u32,
    resources: BTreeSet<String>,
}

// Clock units are microseconds. The queue is the integral and maximum
// number of waiters. The capacity of a pool can change between builds.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Meter {
    name: String,
    slots: u32,
    samples: Vec<(u64, u64, u32)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    ready: bool,
    complete: bool,
    restarts: u32,
    load: Load,
    events: Vec<(u32, u32, u32, u32, bool)>,
    meters: Option<Vec<Meter>>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Surge {
    Calls {
        span: u32,
        deadline: u32,
        timely: [u32; 4],
        late: [u32; 4],
        failed: [u32; 4],
        restarts: u32,
        prior: Vec<u32>,
    },
    Pool {
        span: u32,
        slots: u32,
        prior: Vec<u32>,
        busy: [u64; 4],
        waiting: [u64; 4],
        peak: u32,
    },
}

#[derive(Default)]
struct Counts {
    timely: [u32; 4],
    late: [u32; 4],
    failed: [u32; 4],
    restored: u32,
}

impl Run {
    fn validate(&self, spec: &Load) -> Result<u32, Reason> {
        if !self.complete || !self.ready {
            return Err(Reason::ReportCut);
        }
        if self.load != *spec {
            return Err(Reason::UnclearLink);
        }
        let span = spec
            .count
            .checked_mul(spec.period_us)
            .ok_or(Reason::TooLarge)?;
        if !(1..=4000).contains(&spec.count)
            || !spec.period_us.is_multiple_of(2)
            || !(1..=15_000_000).contains(&span)
            || spec.deadline_us == 0
            || ![&spec.host, &spec.operation, &spec.build]
                .iter()
                .all(|s| records::label(s))
        {
            return Err(Reason::UnknownForm);
        }
        Ok(span)
    }

    fn counts(&self, span: u32) -> Result<Counts, Reason> {
        let n = self.load.count;
        if self.events.len() != (5 * n) as usize {
            return Err(Reason::ReportCut);
        }
        let mut seen = vec![false; self.events.len()];
        let mut stats = Counts::default();
        for &(id, dispatch, queue, total, valid) in &self.events {
            let present = seen.get_mut(id as usize).ok_or(Reason::UnclearLink)?;
            if *present
                || dispatch > self.load.dispatch_limit_us
                || dispatch > total
                || queue > total - dispatch
            {
                return Err(Reason::UnclearLink);
            }
            *present = true;
            let phase = match id / n {
                0 => 0,
                1 | 2 => 1,
                3 => 2,
                _ => 3,
            };
            if !valid {
                stats.failed[phase] += 1;
            } else if total > self.load.deadline_us {
                stats.late[phase] += 1;
            } else {
                stats.timely[phase] += 1;
            }
        }
        let [normal, _, first, last] = stats.timely;

        if self.restarts == 0 && last >= normal {
            stats.restored = if first >= normal { span * 2 } else { span };
        }
        Ok(stats)
    }

    fn inventory(&self, span: u32) -> Result<BTreeMap<&str, &Meter>, Reason> {
        let mut known = BTreeMap::new();
        for meter in self.meters.as_deref().ok_or(Reason::NotRecorded)? {
            if !records::label(&meter.name)
                || !self.load.resources.contains(&meter.name)
                || known.insert(meter.name.as_str(), meter).is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if !(1..=1_000_000).contains(&meter.slots) || meter.samples.len() != 4 {
                return Err(Reason::ReportCut);
            }
            for &(busy, waiting, peak) in &meter.samples {
                if busy > u64::from(span) * u64::from(meter.slots)
                    || waiting > u64::from(span) * u64::from(peak)
                    || waiting < u64::from(peak)
                {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        if known.is_empty() || known.len() != self.load.resources.len() {
            return Err(Reason::NotRecorded);
        }
        Ok(known)
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, history) = records::snapshots::<Run>(text, tree, bases, |s| &s.revision)?;
    let spec = &head.load;
    let span = head.validate(spec)?;
    for base in &history {
        base.validate(spec)?;
    }
    let mut facts = Vec::new();
    let mut add = |suffix: &str, value: f64, observation: Surge| -> Result<(), Reason> {
        let name = format!("{} {suffix}", spec.operation);
        facts.push(observation.fact(row, item, name, value)?);
        Ok(())
    };
    let now = head.counts(span)?;
    let prior = history
        .iter()
        .map(|s| s.counts(span))
        .collect::<Result<Vec<_>, _>>()?;
    if row == "goodput-under-overload" {
        if now.timely[0] == 0 || prior.iter().any(|c| c.timely[0] == 0) {
            return Err(Reason::Undefined);
        }
        for (name, metric) in [("timely", 0), ("recovered us", 1)] {
            let get = |c: &Counts| if metric == 0 { c.timely[1] } else { c.restored };
            add(
                name,
                f64::from(get(&now)),
                Surge::Calls {
                    span,
                    deadline: spec.deadline_us,
                    timely: now.timely,
                    late: now.late,
                    failed: now.failed,
                    restarts: head.restarts,
                    prior: prior.iter().map(get).collect(),
                },
            )?;
        }
    } else {
        let before = history
            .iter()
            .map(|s| s.inventory(span))
            .collect::<Result<Vec<_>, _>>()?;
        for (name, meter) in head.inventory(span)? {
            let slots = meter.slots;
            let busy = std::array::from_fn(|i| meter.samples[i].0);
            let waiting = std::array::from_fn(|i| meter.samples[i].1);
            let peak = meter
                .samples
                .iter()
                .map(|s| s.2)
                .max()
                .ok_or(Reason::ReportCut)?;
            let maximum = *busy.iter().max().ok_or(Reason::ReportCut)?;
            let measured = crate::engine::answer::Amount::Count(maximum)
                .as_number()
                .ok_or(Reason::TooLarge)?;
            let percent = 100.0 * measured / (f64::from(slots) * f64::from(span));
            let capacities = before.iter().map(|b| b[name].slots).collect();
            add(
                name,
                percent,
                Surge::Pool {
                    span,
                    slots,
                    prior: capacities,
                    busy,
                    waiting,
                    peak,
                },
            )?;
        }
    }
    Ok(facts)
}

impl Surge {
    fn fact(
        &self,
        row: &str,
        item: &str,
        name: String,
        value: f64,
    ) -> Result<EvidenceFact, Reason> {
        let base = match self {
            Self::Calls { prior, .. } if prior.len() == 1 => Some(f64::from(prior[0])),
            Self::Pool { .. } | Self::Calls { .. } => None,
        };
        Ok(EvidenceFact {
            row: row.into(),
            item: item.into(),
            name: Some(name),
            path: None,
            line: None,
            unit: None,
            value,
            base,
            tries: None,
            text: Some(serde_json::to_string(self).map_err(|_error| Reason::UnknownForm)?),
        })
    }
}
