//! Merge incident records before subtracting planned maintenance.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Availability {
    goal_ppm: u32,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    requests: Option<[u32; 2]>,
    incidents: Vec<(u32, Option<u32>)>,
    maintenance: Vec<(u32, u32)>,
}

struct Interval {
    start: u32,
    end: u32,
    open: bool,
}

fn union(
    duration: u32,
    records: impl Iterator<Item = (u32, Option<u32>)>,
) -> Result<Vec<Interval>, Reason> {
    let mut sorted = records.collect::<Vec<_>>();
    sorted.sort_unstable_by_key(|r| r.0);
    let mut merged: Vec<Interval> = Vec::new();
    for (start, finish) in sorted {
        let end = finish.unwrap_or(duration);
        if start >= end || end > duration {
            return Err(Reason::UnknownForm);
        }
        if let Some(last) = merged.last_mut()
            && last.end >= start
        {
            last.end = last.end.max(end);
            last.open |= finish.is_none();
        } else {
            merged.push(Interval {
                start,
                end,
                open: finish.is_none(),
            });
        }
    }
    Ok(merged)
}

struct Times {
    exposure: u32,
    down: u32,
    failures: u32,
    open: u32,
}

impl Availability {
    fn observed(&self, duration: u32) -> Result<Times, Reason> {
        if self.maintenance.len() + self.incidents.len() > 4096 {
            return Err(Reason::TooLarge);
        }
        let planned = union(
            duration,
            self.maintenance.iter().map(|&(a, b)| (a, Some(b))),
        )?;
        let excluded = planned.iter().map(|p| p.end - p.start).sum::<u32>();
        let exposure = duration - excluded;
        if exposure == 0 {
            return Err(Reason::Undefined);
        }
        let mut times = Times {
            exposure,
            down: 0,
            failures: 0,
            open: 0,
        };
        let mut first = 0;
        for outage in union(duration, self.incidents.iter().copied())? {
            while first < planned.len() && planned[first].end <= outage.start {
                first += 1;
            }
            let mut lost = outage.end - outage.start;
            for p in &planned[first..] {
                if p.start >= outage.end {
                    break;
                }
                lost -= outage.end.min(p.end) - outage.start.max(p.start);
            }
            if lost > 0 {
                times.down += lost;
                times.failures += 1;
                times.open += u32::from(outage.open);
            }
        }
        Ok(times)
    }

    fn traffic(&self, counts: &mut BTreeMap<&'static str, u32>) -> Result<Metric, Reason> {
        let mut metric = Metric {
            label: "requests".into(),
            value: None,
            beyond: None,
            detail: String::new(),
        };
        if let Some([bad, n]) = self.requests {
            if bad > n {
                return Err(Reason::ReportCut);
            }
            counts.extend([("failed", bad), ("requests", n)]);
            if n > 0 {
                let goal = self.goal_ppm;
                metric.value = Some(f64::from(n - bad) / f64::from(n));
                metric.beyond =
                    Some(u64::from(n - bad) * 1_000_000 < u64::from(goal) * u64::from(n));
                metric.detail = format!(
                    "{} of {n} eligible requests succeeded. Objective {goal} per million.",
                    n - bad
                );
            }
        }
        Ok(metric)
    }
}

impl Observation for Availability {
    const ROW: &'static str = "availability-mttr";
    fn summarize(&self, head: &Self, duration: u32) -> Result<Stats, Reason> {
        if self.goal_ppm != head.goal_ppm || !(1..=1_000_000).contains(&self.goal_ppm) {
            return Err(Reason::UnclearLink);
        }
        let Times {
            down,
            exposure,
            failures,
            open,
        } = self.observed(duration)?;
        let mut counts = BTreeMap::from([
            ("exposure_ms", exposure),
            ("down_ms", down),
            ("failures", failures),
            ("open", open),
            ("goal_ppm", self.goal_ppm),
        ]);
        let up = exposure - down;
        let hours = |ms| f64::from(ms) / 3_600_000.0;
        let mean = |ms| (open == 0 && failures > 0).then(|| hours(ms) / f64::from(failures));
        let time = |label: &str, value, detail: &str| Metric {
            label: label.into(),
            value,
            beyond: None,
            detail: format!(
                "{detail} Exposure {exposure} ms, {failures} outages, {open} still open."
            ),
        };
        let metrics = vec![
            self.traffic(&mut counts)?,
            time(
                "uptime",
                Some(f64::from(up) / f64::from(exposure)),
                "Share of observed time available.",
            ),
            time(
                "downtime hours",
                Some(hours(down)),
                "Time lost outside maintenance.",
            ),
            time("MTTF hours", mean(up), "Mean available time per failure."),
            time("MTTR hours", mean(down), "Mean time to restore service."),
            time(
                "MTBF hours",
                mean(exposure),
                "Mean time between failures including repair.",
            ),
        ];
        Ok(Stats { counts, metrics })
    }
}
