//! Compare groups of lock instances in two completed, serialized test traces.
use super::{EvidenceFact, Reason, records};
use crate::engine::{Graph, Work, facts::FactSet};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    path: String,
    line: u32,
    language: String,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    workers: Vec<String>,
    locks: Vec<String>,
    complete: bool,
    count: usize,
    events: Vec<(usize, String, Action, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Take,
    Drop,
}

fn index(names: &[String]) -> Result<BTreeMap<&str, u32>, Reason> {
    let mut ids = BTreeMap::new();
    for (i, label) in names.iter().enumerate() {
        let id = u32::try_from(i).map_err(|_error| Reason::TooLarge)?;
        if !records::label(label) || ids.insert(label.as_str(), id).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    Ok(ids)
}

struct Visit {
    worker: u32,
    held: Vec<u32>,
}

impl Run {
    fn replay(&self, revision: &str) -> Result<Vec<Visit>, Reason> {
        if self.revision != revision || revision.is_empty() {
            return Err(Reason::OtherTree);
        }
        if !self.complete || self.events.len() != self.count || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        let workers = index(&self.workers)?;
        let locks = index(&self.locks)?;
        let mut stack = Vec::new();
        let mut current = None;
        let mut releasing = false;
        let mut visits = Vec::new();
        let mut edges = 0_usize;
        for (i, (number, thread, action, lock)) in self.events.iter().enumerate() {
            let &worker = workers.get(thread.as_str()).ok_or(Reason::UnclearLink)?;
            let &id = locks.get(lock.as_str()).ok_or(Reason::UnclearLink)?;
            if *number != i + 1 {
                return Err(Reason::ReportCut);
            }
            if current.replace(worker).is_some_and(|prior| prior != worker) {
                return Err(Reason::UnclearLink);
            }
            match action {
                Action::Take => {
                    if stack.len() >= 32 || edges.saturating_add(stack.len()) > 262_144 {
                        return Err(Reason::TooLarge);
                    }
                    if releasing || stack.contains(&id) {
                        return Err(Reason::UnclearLink);
                    }
                    edges += stack.len();
                    stack.push(id);
                }
                Action::Drop => {
                    if !releasing {
                        visits.push(Visit {
                            worker,
                            held: stack.clone(),
                        });
                    }
                    if stack.pop() != Some(id) {
                        return Err(Reason::UnclearLink);
                    }
                    releasing = !stack.is_empty();
                    if !releasing {
                        current = None;
                    }
                }
            }
        }
        if !stack.is_empty() {
            return Err(Reason::ReportCut);
        }
        Ok(visits)
    }

    fn groups(&self, revision: &str) -> Result<BTreeSet<String>, Reason> {
        let visits = self.replay(revision)?;
        let mut edges = Vec::new();
        for visit in &visits {
            for (i, &next) in visit.held.iter().enumerate() {
                edges.extend(visit.held[..i].iter().map(|&prior| (prior, next)));
            }
        }
        let n = u32::try_from(self.locks.len()).map_err(|_error| Reason::TooLarge)?;
        let graph = Graph::from_edges(n, &edges)?;
        let work = Work::new(1_000_000, None, FactSet::default());
        let parts = graph.components(&work)?;
        let mut groups = BTreeMap::<u32, Group<'_>>::new();
        for visit in visits {
            // The first internal edge has the smallest set of possible guards.
            let mut first = BTreeMap::new();
            for (pos, &lock) in visit.held.iter().enumerate() {
                let part = parts.of[lock as usize];
                let start = *first.entry(part).or_insert(pos);
                if start < pos {
                    let outer = &visit.held[..start];
                    groups
                        .entry(part)
                        .and_modify(|g| g.record(visit.worker, outer))
                        .or_insert_with(|| Group::new(visit.worker, outer));
                }
            }
        }
        for (lock, part) in self.locks.iter().zip(parts.of) {
            if let Some(group) = groups.get_mut(&part) {
                group.names.insert(lock.as_str());
            }
        }
        Ok(groups
            .into_values()
            .filter(|g| g.shared && g.guards.is_empty())
            .map(|g| g.names.into_iter().collect::<Vec<_>>().join("+"))
            .collect())
    }
}

struct Group<'a> {
    worker: u32,
    shared: bool,
    guards: Vec<u32>,
    names: BTreeSet<&'a str>,
}

impl Group<'_> {
    fn new(worker: u32, outer: &[u32]) -> Self {
        Self {
            worker,
            shared: false,
            guards: outer.to_vec(),
            names: BTreeSet::new(),
        }
    }

    fn record(&mut self, worker: u32, outer: &[u32]) {
        self.shared |= self.worker != worker;
        self.guards.retain(|id| outer.contains(id));
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let ([base], [old]) = (bases, d.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    if d.format != 1 || d.line == 0 || !super::source(&d.path, &d.name, &d.language) {
        return Err(Reason::UnknownForm);
    }
    let prior = old.groups(base)?;
    let current = d.head.groups(tree)?;
    let mut facts = Vec::new();
    let mut bytes = 0_usize;
    for group in current {
        bytes = bytes.saturating_add(group.len() + d.path.len() + item.len() + 512);
        if bytes > 8 << 20 {
            return Err(Reason::TooLarge);
        }
        facts.push(EvidenceFact {
            row: "lock-order-cycles".into(),
            item: item.into(),
            path: Some(d.path.clone()),
            line: Some(d.line),
            name: Some(format!("{}/{group}", d.name)),
            value: 1.0,
            base: Some(f64::from(prior.contains(&group))),
            unit: None,
            tries: None,
            text: Some("Workers took these locks in a cyclic order during the test".into()),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn trace(pattern: &str) -> Run {
        let mut events = Vec::new();
        for entry in pattern.split_whitespace() {
            let (worker, order) = entry.split_at(1);
            for lock in order.chars() {
                events.push((
                    events.len() + 1,
                    worker.into(),
                    Action::Take,
                    lock.to_string(),
                ));
            }
            for lock in order.chars().rev() {
                events.push((
                    events.len() + 1,
                    worker.into(),
                    Action::Drop,
                    lock.to_string(),
                ));
            }
        }
        Run {
            revision: "new".into(),
            workers: vec!["x".into(), "y".into()],
            locks: "abcgh".chars().map(|c| c.to_string()).collect(),
            complete: true,
            count: events.len(),
            events,
        }
    }
    #[test]
    fn only_a_common_outer_lock_excludes_a_shared_group() {
        for p in ["xab xba", "xgab ygba", "xab yab", "xghab yhgba"] {
            let parts = trace(p).groups("new").unwrap();
            if p == "xghab yhgba" {
                assert_eq!(parts, BTreeSet::from(["g+h".to_owned()]));
            } else {
                assert!(parts.is_empty());
            }
        }
        for p in ["xab yba", "xgab yhba", "xgab ygba xab"] {
            assert_eq!(
                trace(p).groups("new").unwrap(),
                BTreeSet::from(["a+b".to_owned()])
            );
        }
        assert_eq!(
            trace("xab ybc xca").groups("new").unwrap(),
            BTreeSet::from(["a+b+c".to_owned()])
        );
    }
    #[test]
    fn missing_or_ambiguous_events_leave_the_order_open() {
        for p in ["xaa", "xac yz", "zab"] {
            assert_eq!(trace(p).groups("new"), Err(Reason::UnclearLink));
        }
        let mut run = trace("xab yba");
        run.events[1].1 = "y".into();
        assert_eq!(run.groups("new"), Err(Reason::UnclearLink));
        run.events.pop();
        assert_eq!(run.groups("new"), Err(Reason::ReportCut));
    }
}
