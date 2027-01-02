//! Only aggregated errors and simulated totals cross the recorder boundary.
use super::{Deserialize, EvidenceFact, Reason, records};
use crate::engine::answer::Amount;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    revision: String,
    complete: bool,
    dataset: String,
    model: String,
    forecast: String,
    outcome: String,
    rows: u32,
    bins: u32,
    occupied: u32,
    seed: u32,
    draws: u32,
    percentile: u32,
    error_nano: u64,
    brier: f64,
    limit_nano: u64,
    simulated_total_nano: u64,
}

fn share(part: u64, whole: u64) -> Result<f64, Reason> {
    Amount::Share { part, whole }
        .as_number()
        .filter(|v| (0.0..=1.0).contains(v))
        .ok_or(Reason::UnknownForm)
}

impl Export {
    fn names(&self) -> [&str; 4] {
        [&self.dataset, &self.model, &self.forecast, &self.outcome]
    }

    fn scores(&self, head: &Self) -> Result<[f64; 4], Reason> {
        if !self.complete
            || !(1..=1_000_000).contains(&self.rows)
            || !(1..=self.rows.min(128)).contains(&self.bins)
            || !(1..=self.bins).contains(&self.occupied)
            || !(1..=10_000).contains(&self.draws)
            || !(1..=99).contains(&self.percentile)
            || u64::from(self.rows) * u64::from(self.draws) > 5_000_000
        {
            return Err(Reason::ReportCut);
        }
        if !self.names().iter().all(|s| records::label(s))
            || self.forecast == self.outcome
            || self.names() != head.names()
            || self.seed != head.seed
            || self.draws != head.draws
            || self.bins != head.bins
            || self.percentile != head.percentile
        {
            return Err(Reason::UnclearLink);
        }
        let scale = u64::from(self.rows) * 1_000_000_000;
        let error = share(self.error_nano, scale)?;
        let limit = share(self.limit_nano, scale)?;
        let draws = u64::from(self.draws);
        let mean = share(self.simulated_total_nano, scale * draws)?;
        let rank = (draws * u64::from(self.percentile)).div_ceil(100);
        // The selected order statistic bounds the sum of all simulated errors.
        if !(0.0..=1.0).contains(&self.brier)
            || error * error > self.brier + 2.0 * f64::EPSILON
            || self.simulated_total_nano < (draws - rank + 1) * self.limit_nano
            || self.simulated_total_nano > rank * self.limit_nano + (draws - rank) * scale
        {
            return Err(Reason::UnknownForm);
        }
        Ok([error, self.brier, mean, limit])
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Export>(text, tree, bases, |s| &s.revision)?;
    let scores = head.scores(&head)?;
    let history = old
        .iter()
        .map(|s| s.scores(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let settings = [
        head.rows,
        head.bins,
        head.occupied,
        head.draws,
        head.seed,
        head.percentile,
    ];
    let mut facts = Vec::new();
    for (index, metric) in ["ECE", "Brier", "expected ECE"].into_iter().enumerate() {
        let prior = history.iter().map(|s| s[index]).collect::<Vec<_>>();
        let payload = (
            settings,
            metric,
            scores[3],
            head.error_nano > head.limit_nano,
            &prior,
        );
        facts.push(EvidenceFact {
            row: "calibration-error".into(),
            item: item.into(),
            unit: Some("score".into()),
            name: Some(format!("{} / {} / {metric}", head.dataset, head.model)),
            value: scores[index],
            base: match prior.as_slice() {
                [one] => Some(*one),
                _ => None,
            },
            text: Some(serde_json::to_string(&payload).map_err(|_error| Reason::UnknownForm)?),
            line: None,
            path: None,
            tries: None,
        });
    }
    Ok(facts)
}
