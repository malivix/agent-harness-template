//! Compare request counters with their declared response and error budgets.
use super::{BTreeMap, Deserialize, Metric, Observation, Reason, Stats};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Responses {
    target_ms: u32,
    satisfied: u32,
    tolerating: u32,
    errors: u32,
    total: u32,
}

impl Observation for Responses {
    const ROW: &'static str = "apdex";
    fn summarize(&self, head: &Self, duration: u32) -> Result<Stats, Reason> {
        let Self {
            target_ms,
            satisfied,
            tolerating,
            errors,
            total,
        } = *self;
        if target_ms == 0 || target_ms != head.target_ms {
            return Err(Reason::UnclearLink);
        }
        if total == 0
            || satisfied > total
            || tolerating > total - satisfied
            || errors > total - satisfied - tolerating
        {
            return Err(Reason::ReportCut);
        }
        let score = (f64::from(satisfied) + f64::from(tolerating) / 2.0) / f64::from(total);
        Ok(Stats {
            counts: BTreeMap::from([
                ("target_ms", target_ms),
                ("satisfied", satisfied),
                ("tolerating", tolerating),
                ("errors", errors),
                ("total", total),
            ]),
            metrics: vec![Metric {
                label: format!("T {target_ms} ms / {duration} ms"),
                value: Some(score),
                beyond: None,
                detail: format!(
                    "Target {target_ms} ms. Of {total} requests, {satisfied} met the goal and {tolerating} took up to four times as long. All {errors} errors count as frustrated."
                ),
            }],
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::adapters::operations) struct Burn {
    goal_ppm: u32,
    budget_ppm: u32,
    period_ms: u32,
    recent_ms: u32,
    all: [u32; 2],
    recent: [u32; 2],
    reset: bool,
}

impl Burn {
    fn policy(&self) -> [u32; 4] {
        [
            self.goal_ppm,
            self.budget_ppm,
            self.period_ms,
            self.recent_ms,
        ]
    }

    fn validate(&self, head: &Self, duration: u32) -> Result<(), Reason> {
        let [goal, budget, period, recent] = self.policy();
        if self.policy() != head.policy()
            || !(1..1_000_000).contains(&goal)
            || !(1..=1_000_000).contains(&budget)
            || period < duration
            || !(1..duration).contains(&recent)
        {
            return Err(Reason::UnclearLink);
        }
        let [bad, total] = self.all;
        let [b, n] = self.recent;
        if self.reset || n == 0 || n > total || b > n || b > bad || bad - b > total - n {
            return Err(Reason::ReportCut);
        }
        Ok(())
    }
}

impl Observation for Burn {
    const ROW: &'static str = "error-budget-burn";
    fn summarize(&self, head: &Self, duration: u32) -> Result<Stats, Reason> {
        self.validate(head, duration)?;
        let [goal, budget, period, short] = self.policy();
        let limit = f64::from(budget) * f64::from(period) / (1e6 * f64::from(duration));
        let allowed = 1_000_000 - goal;
        // The short window is a suffix. Both must exceed the same long-window boundary.
        // Even the largest product uses at most 104 bits.
        let over = |[bad, total]: [u32; 2]| {
            u128::from(bad) * 1_000_000_000_000 * u128::from(duration)
                > u128::from(budget) * u128::from(period) * u128::from(total) * u128::from(allowed)
        };
        let both = over(self.all) && over(self.recent);
        let metric = |label: &str, ms, [bad, total]: [u32; 2]| Metric {
            label: label.into(),
            value: Some(f64::from(bad) * 1e6 / (f64::from(total) * f64::from(allowed))),
            beyond: Some(both),
            detail: format!(
                "{bad} of {total} requests failed in {ms} ms. Objective {goal} per million. Both windows must exceed {limit} times the error allowance."
            ),
        };
        Ok(Stats {
            counts: BTreeMap::from([
                ("goal_ppm", goal),
                ("budget_ppm", budget),
                ("period_ms", period),
                ("recent_ms", short),
                ("bad", self.all[0]),
                ("total", self.all[1]),
                ("recent_bad", self.recent[0]),
                ("recent_total", self.recent[1]),
            ]),
            metrics: vec![
                metric("long", duration, self.all),
                metric("short", short, self.recent),
            ],
        })
    }
}
