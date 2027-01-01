//! Consecutive completed visits to each lock. Count observed directed
//! block pairs, never hypothetical pairs inferred from the number of blocks.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trace {
    format: u32,
    name: String,
    language: String,
    path: String,
    line: u32,
    revision: String,
    blocks: Vec<String>,
    complete: bool,
    count: usize,
    visits: Vec<(usize, String, String, String)>,
}

struct Observed<'a> {
    missing: Vec<&'a str>,
    pairs: usize,
    eligible: usize,
}

impl Trace {
    fn observe(&self) -> Result<Observed<'_>, Reason> {
        if self.count != self.visits.len() || !self.complete || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        let mut last = BTreeMap::new();
        let mut locks = BTreeMap::new();
        let mut paired = BTreeSet::new();
        let mut shared = BTreeSet::new();
        let mut pairs = BTreeSet::new();
        for (i, (number, worker, lock, block)) in self.visits.iter().enumerate() {
            if i + 1 != *number {
                return Err(Reason::ReportCut);
            }
            if ![worker, lock, block].iter().all(|s| records::label(s))
                || locks.insert(block, lock).is_some_and(|prior| prior != lock)
            {
                return Err(Reason::UnclearLink);
            }
            if let Some((other, previous)) = last.insert(lock, (worker, block))
                && other != worker
            {
                shared.insert(lock);
                paired.extend([previous, block]);
                pairs.insert((lock, previous, block));
            }
        }
        let mut changed = BTreeSet::new();
        let mut missing = Vec::new();
        let mut eligible = 0;
        for block in &self.blocks {
            if !changed.insert(block) {
                return Err(Reason::UnclearLink);
            }
            let lock = locks.get(block).ok_or(Reason::PartUnread)?;
            if shared.contains(lock) {
                eligible += 1;
                if !paired.contains(block) {
                    missing.push(block.as_str());
                }
            }
        }
        Ok(Observed {
            missing,
            pairs: pairs.len(),
            eligible,
        })
    }
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Trace = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if d.revision != tree || tree.is_empty() {
        return Err(Reason::OtherTree);
    }
    if d.format != 1
        || d.blocks.is_empty()
        || d.line == 0
        || !matches!(d.language.as_str(), "rust" | "go")
        || !super::records::source(&d.path, &d.name, &d.language)
    {
        return Err(Reason::UnknownForm);
    }
    let seen = d.observe()?;
    if (seen.missing.len() + 3).saturating_mul(d.path.len() + item.len() + 512) > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    let fact = |name: String, unit: Option<String>, value: f64| EvidenceFact {
        row: "sync-pair-coverage".into(),
        item: item.into(),
        path: Some(d.path.clone()),
        line: Some(d.line),
        name: Some(name),
        value,
        base: None,
        unit,
        tries: None,
        text: Some("No handoff between workers included this changed block".into()),
    };
    let mut facts = Vec::new();
    for (unit, n) in [
        ("pairs", seen.pairs),
        ("eligible", seen.eligible),
        ("unpaired", seen.missing.len()),
    ] {
        let number = u32::try_from(n).map_err(|_error| Reason::TooLarge)?;
        facts.push(fact(d.name.clone(), Some(unit.into()), f64::from(number)));
    }
    for block in seen.missing {
        facts.push(fact(format!("{}/{block}", d.name), None, 1.0));
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_different_worker_on_the_same_instance_counts() {
        let mut data = serde_json::json!({"format":1,"name":"batch","language":"go","path":"queue.go","line":2,
            "revision":"new","complete":true,"count":5,"blocks":["first","last","other"],
            "visits":[[1,"a","l","first"],[2,"b","r","other"],[3,"a","l","second"],[4,"b","l","last"],[5,"a","l","second"]]});
        let check = |v: &serde_json::Value| read(&v.to_string(), "orders", "new");
        let facts = check(&data).unwrap();
        assert_eq!(facts[0].value, 2.0);
        assert_eq!(facts[1].value, 2.0);
        assert_eq!(facts[2].value, 1.0);
        assert_eq!(facts[3].name.as_deref(), Some("batch/first"));
        data["visits"][4][2] = "r".into();
        assert_eq!(check(&data).unwrap_err(), Reason::UnclearLink);
    }
}
