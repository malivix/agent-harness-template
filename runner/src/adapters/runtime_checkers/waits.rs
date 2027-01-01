//! Compare the share of worker time spent waiting for one named lock.
use super::{EvidenceFact, Reason, records};
use crate::engine::answer::Amount;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    format: u32,
    name: String,
    language: String,
    path: String,
    line: u32,
    unit: String,
    workers: u32,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    host: String,
    workload: String,
    dedicated: bool,
    complete: bool,
    elapsed: u64,
    waits: Vec<u64>,
}

impl Run {
    fn totals(&self, revision: &str, workers: u32) -> Result<(f64, f64), Reason> {
        if revision.is_empty() || revision != self.revision {
            return Err(Reason::OtherTree);
        }
        if !self.complete || self.waits.len() != workers as usize {
            return Err(Reason::ReportCut);
        }
        if !self.dedicated {
            return Err(Reason::SharedHost);
        }
        if workers < 2 || self.elapsed == 0 || self.waits.iter().any(|&w| w > self.elapsed) {
            return Err(Reason::UnknownForm);
        }
        let capacity = self
            .elapsed
            .checked_mul(u64::from(workers))
            .filter(|n| *n < 9_000_000_000_000_000)
            .ok_or(Reason::TooLarge)?;
        let number = |n| Amount::Count(n).as_number().ok_or(Reason::TooLarge);
        Ok((number(self.waits.iter().sum())?, number(capacity)?))
    }
}
pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Pair = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if d.format != 1
        || d.line == 0
        || d.unit != "ns"
        || !matches!(d.language.as_str(), "rust" | "go")
        || !super::records::source(&d.path, &d.name, &d.language)
        || !records::label(&d.head.workload)
        || !records::label(&d.head.host)
    {
        return Err(Reason::UnknownForm);
    }
    let (base, old) = super::records::comparison(bases, &d.bases)?;
    if d.head.workload != old.workload || d.head.host != old.host {
        return Err(Reason::UnknownForm);
    }
    let (wait, capacity) = d.head.totals(tree, d.workers)?;
    let (old_wait, old_capacity) = old.totals(base, d.workers)?;
    let fact = |unit: &str, value, before| EvidenceFact {
        row: "lock-contention".into(),
        item: item.into(),
        path: Some(d.path.clone()),
        line: Some(d.line),
        name: Some(d.name.clone()),
        value,
        base: Some(before),
        unit: Some(unit.into()),
        tries: None,
        text: None,
    };
    Ok(vec![
        fact("wait", wait, old_wait),
        fact("all", capacity, old_capacity),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waits_cannot_exceed_the_available_time() {
        let mut run = Run {
            revision: "x".into(),
            host: "lab".into(),
            workload: "fixed".into(),
            dedicated: true,
            complete: true,
            elapsed: 20,
            waits: vec![10, 20],
        };
        assert_eq!(run.totals("x", 2), Ok((30.0, 40.0)));
        assert_eq!(run.totals("x", 3), Err(Reason::ReportCut));
        run.elapsed = 19;
        assert_eq!(run.totals("x", 2), Err(Reason::UnknownForm));
        run.elapsed = u64::MAX;
        assert_eq!(run.totals("x", 2), Err(Reason::TooLarge));
        run.dedicated = false;
        assert_eq!(run.totals("x", 2), Err(Reason::SharedHost));
    }
}
