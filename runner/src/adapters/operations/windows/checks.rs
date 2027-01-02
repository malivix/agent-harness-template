//! Required results may arrive after a newer revision has already reported.
use super::{
    BTreeMap, Deserialize, Metric, Observation, Reason, Stats, median, percentile, records, seconds,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Green,
    Red,
    Optional,
    Pending,
    Cancel,
    Superseded,
}
impl Status {
    fn terminal(self) -> bool {
        matches!(self, Self::Green | Self::Red)
    }
}
#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Lane {
    Main,
    Branch,
}

type Push = (String, u32, Lane, Vec<(Status, Option<u32>)>);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Checks {
    initial: Status,
    goal_s: u32,
    pushes: Vec<Push>,
}

#[derive(Default)]
struct Timeline {
    waits: Vec<u32>,
    pending: u32,
    main: BTreeMap<u32, (u32, Status)>,
}
impl Timeline {
    fn collect(&mut self, (_, start, branch, results): &Push, end: u32) -> Result<(), Reason> {
        let mut pending = false;
        let mut by_time = BTreeMap::new();
        for &(state, when) in results {
            if state == Status::Pending && when.is_none() && !pending {
                pending = true;
                continue;
            }
            let done = when.ok_or(Reason::ReportCut)?;
            if done < *start || done >= end || state == Status::Pending {
                return Err(Reason::UnknownForm);
            }
            if state == Status::Optional {
                continue;
            }
            if by_time.insert(done, state).is_some() {
                return Err(Reason::UnclearLink);
            }
            if *branch == Lane::Main && state.terminal() {
                let newest = self.main.entry(done).or_insert((*start, state));
                if *start > newest.0 {
                    *newest = (*start, state);
                }
            }
        }
        if let Some((&last, status)) = by_time.last_key_value()
            && !pending
            && status.terminal()
        {
            self.waits.push(last - *start);
        } else {
            self.pending += 1;
        }
        Ok(())
    }

    fn outages(&self, initial: Status) -> Result<Option<(u32, u32)>, Reason> {
        if !initial.terminal() {
            return Err(Reason::UnknownForm);
        }
        let mut red = (initial == Status::Red).then_some(0);
        let (mut total, mut longest, mut latest) = (0, 0, 0);
        for (&done, &(push, state)) in &self.main {
            if push < latest {
                continue;
            }
            latest = push;
            if state == Status::Red {
                red.get_or_insert(done);
            } else if let Some(start) = red.take() {
                let elapsed = done - start;
                total += elapsed;
                longest = longest.max(elapsed);
            }
        }
        Ok(red.is_none().then_some((total, longest)))
    }
}

impl Observation for Checks {
    fn summarize(&self, head: &Self, duration: u32, row: &str) -> Result<Stats, Reason> {
        let end = seconds(duration)?;
        if self.goal_s == 0 || self.goal_s != head.goal_s || !self.initial.terminal() {
            return Err(Reason::UnclearLink);
        }
        let mut ids = BTreeSet::new();
        let mut main = BTreeSet::new();
        let mut timeline = Timeline::default();
        for push in &self.pushes {
            let (id, at, branch, _) = push;
            if !records::label(id)
                || !ids.insert(id)
                || *at >= end
                || (*branch == Lane::Main && !main.insert(at))
            {
                return Err(Reason::UnclearLink);
            }
            timeline.collect(push, end)?;
        }
        timeline.waits.sort_unstable();
        let done = u32::try_from(timeline.waits.len()).map_err(|_error| Reason::TooLarge)?;
        let pending = timeline.pending;
        let counts = BTreeMap::from([
            ("completed", done),
            ("pending", pending),
            ("goal_s", self.goal_s),
        ]);
        let make =
            |metric: &str, value: Option<f64>, beyond: Option<bool>, detail: String| Metric {
                label: format!("{metric} / {end} s"),
                value,
                beyond,
                detail,
            };
        let metrics = match row {
            "ci-wait-time" => {
                let detail = format!(
                    "From push through the last required attempt. {done} completed, {pending} pending or cancelled. P95 goal {} seconds.",
                    self.goal_s
                );
                let top = percentile(&timeline.waits, 95);
                let minutes = |s: f64| s / 60.0;
                vec![
                    make(
                        "P50 minutes",
                        median(&timeline.waits).map(minutes),
                        None,
                        detail.clone(),
                    ),
                    make(
                        "P95 minutes",
                        top.map(minutes),
                        top.map(|s| s > f64::from(self.goal_s)),
                        detail,
                    ),
                ]
            }
            "broken-main-time" => {
                let spans = timeline.outages(self.initial)?;
                vec![
                    make(
                        "red share",
                        spans.map(|(t, _)| f64::from(t) / f64::from(end)),
                        None,
                        "Share of the window with failing required results on main.".into(),
                    ),
                    make(
                        "longest hours",
                        spans.map(|(_, t)| f64::from(t) / 3600.0),
                        None,
                        "Longest continuous failure on main within this window.".into(),
                    ),
                ]
            }
            _ => return Err(Reason::UnknownForm),
        };
        Ok(Stats { counts, metrics })
    }
}
