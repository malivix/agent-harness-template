//! Exact linearizability of short, complete, single-key register operations.
//! The whole history is linearizable iff each key's projection is.
use super::{EvidenceFact, Reason, records};
use crate::engine::{Work, facts::FactSet};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    revision: String,
    ready: bool,
    complete: bool,
    initial: i64,
    count: usize,
    events: Vec<Event>,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Read,
    Write,
}

// Invocation and return sequence numbers, public key label, operation,
// and either the value returned or the value successfully written.
#[derive(Deserialize)]
struct Event(u64, u64, String, Kind, i64);

struct Search<'a> {
    order: Vec<(&'a Event, u64)>,
    failed: HashSet<(u64, i64)>,
    work: &'a Work,
}

impl Search<'_> {
    // Choose the next operation among calls that have no remaining
    // real-time predecessor. The remaining set and value determine
    // every possible suffix, regardless of how that state was reached.
    fn fits(&mut self, left: u64, value: i64) -> Result<bool, Reason> {
        if left == 0 {
            return Ok(true);
        }
        self.work.draw(1 + u64::from(left.count_ones()))?;
        if self.failed.contains(&(left, value)) {
            return Ok(false);
        }
        let mut options = left;
        while options != 0 {
            let i = options.trailing_zeros();
            options &= options - 1;
            let (event, before) = self.order[i as usize];
            if before & left != 0 {
                continue;
            }
            let next = match event.3 {
                Kind::Read if event.4 != value => continue,
                Kind::Read => value,
                Kind::Write => event.4,
            };
            if self.fits(left ^ (1u64 << i), next)? {
                return Ok(true);
            }
        }
        self.failed.insert((left, value));
        Ok(false)
    }
}

fn possible(events: &[&Event], work: &Work) -> Result<bool, Reason> {
    if events.len() > 64 {
        return Err(Reason::TooLarge);
    }
    work.draw((events.len() * events.len()) as u64)?;
    let mut order = Vec::new();
    let mut left = 0u64;
    for (i, &event) in events.iter().enumerate() {
        let mut before = 0u64;
        for (j, other) in events.iter().enumerate() {
            if other.1 < event.0 {
                before |= 1u64 << j;
            }
        }
        order.push((event, before));
        left |= 1u64 << i;
    }
    Search {
        order,
        failed: HashSet::new(),
        work,
    }
    .fits(left, 0)
}

fn keys(head: &History) -> Result<BTreeMap<&str, Vec<&Event>>, Reason> {
    if !head.ready || !head.complete || head.count != head.events.len() {
        return Err(Reason::ReportCut);
    }
    if head.count == 0 {
        return Err(Reason::NoSamples);
    }
    if head.initial != 0 {
        return Err(Reason::UnknownForm);
    }
    let mut seen = BTreeSet::new();
    let mut keys = BTreeMap::<&str, Vec<_>>::new();
    for event in &head.events {
        if !records::label(&event.2)
            || event.0 >= event.1
            || !seen.insert(event.0)
            || !seen.insert(event.1)
        {
            return Err(Reason::UnclearLink);
        }
        keys.entry(&event.2).or_default().push(event);
    }
    for calls in keys.values_mut() {
        calls.sort_unstable_by_key(|event| event.0);
    }
    Ok(keys)
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let data: records::Report<History> =
        serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    records::validate(
        data.format,
        &data.producer,
        &data.version,
        &data.head.revision,
        tree,
    )?;
    if !data.complete || !data.bases.is_empty() {
        return Err(Reason::ReportCut);
    }
    let mut facts = Vec::new();
    let budget = Work::new(8_000_000, None, FactSet::default());
    for (name, events) in keys(&data.head)? {
        let unit = match possible(&events, &budget) {
            Ok(true) => "consistent",
            Ok(false) => "impossible",
            Err(Reason::WorkLimit) => "work_limit",
            Err(Reason::TooLarge) => "too_many_operations",
            Err(reason) => return Err(reason),
        };
        facts.push(EvidenceFact {
            row: "linearizability".into(),
            item: item.into(),
            name: Some(name.into()),
            path: None,
            line: None,
            unit: Some(unit.into()),
            value: f64::from(u8::from(unit == "impossible")),
            base: None,
            tries: None,
            text: Some(events.len().to_string()),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exhausting_the_search_cannot_prove_an_order_impossible() {
        let events = [
            Event(1, 4, "a".into(), Kind::Write, 1),
            Event(2, 3, "a".into(), Kind::Read, 0),
        ];
        let history = events.iter().collect::<Vec<_>>();
        let check = |cost| possible(&history, &Work::new(cost, None, FactSet::default()));
        assert_eq!(check(5), Err(Reason::WorkLimit));
        assert_eq!(check(100), Ok(true));
    }
}
