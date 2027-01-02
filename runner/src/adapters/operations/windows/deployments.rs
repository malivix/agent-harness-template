//! First live delivery, intervention and restoration are separate events.
use super::{
    BTreeMap, Deserialize, Metric, Observation, Reason, Stats, median, percentile, records, seconds,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Live,
    Skip,
    Rework,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Deployments {
    changes: Vec<(String, i32)>,
    runs: Vec<(String, u32, Vec<String>, Kind)>,
    incidents: Vec<(String, Option<String>, Option<u32>)>,
}

#[derive(Default)]
struct Delivery<'a> {
    live: BTreeMap<&'a str, u32>,
    first: BTreeMap<&'a str, u32>,
    rework: u32,
}

impl Deployments {
    fn delivery(&self, end: u32) -> Result<Delivery<'_>, Reason> {
        let mut commits = BTreeMap::new();
        for (alias, at) in &self.changes {
            if !records::label(alias)
                || i64::from(*at) >= i64::from(end)
                || commits.insert(alias, *at).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        let mut seen = BTreeSet::new();
        let mut linked = BTreeSet::new();
        let mut result = Delivery::default();
        for (run, at, keys, kind) in &self.runs {
            if !records::label(run) || !seen.insert(run) || *at >= end {
                return Err(Reason::UnclearLink);
            }
            if *kind != Kind::Skip {
                result.live.insert(run, *at);
                result.rework += u32::from(*kind == Kind::Rework);
            }
            let mut included = BTreeSet::new();
            for key in keys {
                let t = commits.get(key).ok_or(Reason::UnclearLink)?;
                linked.insert(key);
                let delta = u32::try_from(i64::from(*at) - i64::from(*t))
                    .map_err(|_error| Reason::UnknownForm)?;
                if !included.insert(key) {
                    return Err(Reason::UnclearLink);
                }
                if *kind != Kind::Skip {
                    let first = result.first.entry(key).or_insert(delta);
                    *first = (*first).min(delta);
                }
            }
        }
        if linked.len() != commits.len() {
            return Err(Reason::UnclearLink);
        }
        Ok(result)
    }

    fn outages<'a>(
        &'a self,
        live: &BTreeMap<&str, u32>,
        end: u32,
    ) -> Result<BTreeMap<&'a str, Option<u32>>, Reason> {
        let mut linked = BTreeMap::new();
        let mut ids = BTreeSet::new();
        for (id, run, done) in &self.incidents {
            if !records::label(id) || !ids.insert(id) || done.is_some_and(|t| t > end) {
                return Err(Reason::UnclearLink);
            }
            let Some(key) = run else { continue };
            let start = live.get(key.as_str()).ok_or(Reason::UnclearLink)?;
            let gap = done
                .map(|t| t.checked_sub(*start).ok_or(Reason::UnknownForm))
                .transpose()?;
            let entry = linked.entry(key.as_str()).or_insert(gap);
            *entry = entry.zip(gap).map(|(a, b)| a.max(b));
        }
        Ok(linked)
    }
}

impl Observation for Deployments {
    fn summarize(&self, _head: &Self, duration: u32, row: &str) -> Result<Stats, Reason> {
        let end = seconds(duration)?;
        let delivery = self.delivery(end)?;
        let linked = self.outages(&delivery.live, end)?;
        let mut elapsed = delivery.first.values().copied().collect::<Vec<_>>();
        let mut recovery = linked.values().filter_map(|t| *t).collect::<Vec<_>>();
        elapsed.sort_unstable();
        recovery.sort_unstable();
        let count = |n| u32::try_from(n).map_err(|_error| Reason::TooLarge);
        let deployed = count(delivery.live.len())?;
        let failed = count(linked.len())?;
        let changes = count(elapsed.len())?;
        let unresolved = failed - count(recovery.len())?;
        let counts = BTreeMap::from([
            ("deployments", deployed),
            ("changes", changes),
            ("failed_deployments", failed),
            ("rework", delivery.rework),
            ("unresolved", unresolved),
        ]);
        let make = |name: &str, value: Option<f64>, detail: String| Metric {
            label: format!("{name} / {end} s"),
            value,
            beyond: None,
            detail,
        };
        let share = |n| (deployed > 0).then(|| f64::from(n) / f64::from(deployed));
        let hours = |n: f64| n / 3600.0;
        let note = format!("From commit to first live delivery for {changes} changes.");
        let metrics = match row {
            "lead-time-frequency" => vec![
                make("median hours", median(&elapsed).map(hours), note.clone()),
                make("P90 hours", percentile(&elapsed, 90).map(hours), note),
                make(
                    "per day",
                    Some(f64::from(deployed) * 86400.0 / f64::from(end)),
                    format!(
                        "{deployed} live deployments in {end} seconds. Repeated deliveries count."
                    ),
                ),
            ],
            "change-fail-rate" => vec![
                make(
                    "failed",
                    share(failed),
                    format!(
                        "{failed} of {deployed} deployments needed intervention. {unresolved} still open."
                    ),
                ),
                make(
                    "rework",
                    share(delivery.rework),
                    format!(
                        "{} of {deployed} deployments responded to an incident.",
                        delivery.rework
                    ),
                ),
            ],
            "failed-deploy-recovery" => vec![make(
                "recovery hours",
                if unresolved == 0 {
                    median(&recovery).map(hours)
                } else {
                    None
                },
                format!(
                    "Median time from deployment to last confirmed restoration across {failed} affected deployments."
                ),
            )],
            _ => return Err(Reason::UnknownForm),
        };
        Ok(Stats { counts, metrics })
    }
}
