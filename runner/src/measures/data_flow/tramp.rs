//! Parameters passed unchanged through at least three project calls.
mod uses;
use super::{Answers, TRAMP, View};
use crate::engine::answer::{BaseMatch, Finding, PairKind, Place, Reason};
use crate::engine::facts::{FileRecord, FunctionFlags, NameId, RowRef};
use crate::engine::{Project, Work};
use crate::measures::is_changed;
use crate::measures::shape::functions::{Old, bases, old};
use std::collections::{HashMap, HashSet};
pub(super) use uses::read;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Param {
    owner: RowRef,
    name: NameId,
}

type Edge = Result<Option<Param>, Reason>;
type Length = Result<usize, Reason>;

#[derive(Default)]
struct Graph {
    nodes: Vec<Param>,
    next: HashMap<Param, Edge>,
    distance: HashMap<Param, Length>,
    // Each destination precedes its callers, except within a collapsed cycle.
    order: Vec<Param>,
}

impl Graph {
    fn build(project: &Project, work: &Work) -> Result<Self, Reason> {
        let targets = uses::Targets::new(project, work)?;
        let mut graph = Self::default();
        for r in project.records() {
            work.draw(1 + r.functions.len() as u64 + 10 * r.parameters.len() as u64)?;
            graph.add(project, r, &targets, work)?;
        }
        graph.measure();
        Ok(graph)
    }
    fn add(
        &mut self,
        project: &Project,
        r: &FileRecord,
        targets: &uses::Targets,
        work: &Work,
    ) -> Result<(), Reason> {
        let args = targets.arguments(project, r, work)?;
        for (row, f) in (0u32..).zip(&r.functions) {
            if f.parameters.is_empty() || f.flags.has(FunctionFlags::NO_BODY) {
                continue;
            }
            let owner = RowRef { file: r.file, row };
            let edges = if r.gaps.is_empty() && targets.kept.contains(&owner) {
                project
                    .def_use(owner, work)
                    .and_then(|u| uses::edges(u, row, &args, work))
            } else {
                Err(Reason::PartUnread)
            };
            for p in f.parameters.of(&r.parameters) {
                let Some(name) = p.name else { continue };
                let key = Param { owner, name };
                let edge = match &edges {
                    Ok(by_name) => by_name
                        .get(&name)
                        .copied()
                        .unwrap_or(Err(Reason::UnknownForm)),
                    Err(why) => Err(*why),
                };
                self.nodes.push(key);
                self.next.insert(key, edge);
            }
        }
        Ok(())
    }
    // A parameter has at most one successor. Reaching a pending node
    // closes a cycle. Internal calls of that cycle add no hops.
    fn measure(&mut self) {
        let mut stack = Vec::new();
        for i in 0..self.nodes.len() {
            let start = self.nodes[i];
            if self.distance.contains_key(&start) {
                continue;
            }
            self.walk(start, &mut stack);
        }
    }
    fn walk(&mut self, start: Param, stack: &mut Vec<Param>) {
        let mut pending = HashMap::new();
        let mut here = start;
        let mut length = loop {
            if let Some(&known) = self.distance.get(&here) {
                break known;
            }
            if let Some(&first) = pending.get(&here) {
                for key in stack.drain(first..) {
                    self.order.push(key);
                    self.distance.insert(key, Ok(0));
                }
                break Ok(0);
            }
            let step = self
                .next
                .get(&here)
                .copied()
                .unwrap_or(Err(Reason::PartUnread));
            if let Ok(Some(target)) = step {
                pending.insert(here, stack.len());
                stack.push(here);
                here = target;
            } else {
                let end = step.map(|_| 0);
                self.order.push(here);
                self.distance.insert(here, end);
                break end;
            }
        };
        for key in stack.drain(..).rev() {
            length = length.map(|n| n + 1);
            self.distance.insert(key, length);
            self.order.push(key);
        }
    }

    fn destination(&self, key: Param) -> Edge {
        match self
            .distance
            .get(&key)
            .copied()
            .ok_or(Reason::PartUnread)??
        {
            0 => Ok(None),
            _ => self.next[&key],
        }
    }

    fn matches(
        &self,
        head: &Project,
        base: &Project,
        i: usize,
        work: &Work,
    ) -> Result<HashMap<Param, Result<bool, Reason>>, Reason> {
        let previous = Self::build(base, work)?;
        work.draw(self.order.len() as u64 * 8)?;
        let mut paired = HashMap::new();
        let mut same = HashMap::new();
        for &key in &self.order {
            let file = head
                .sources()
                .file(key.owner.file)
                .ok_or(Reason::PartUnread)?;
            let prior = match old(base, i, key.owner, file) {
                Old::Absent => Ok(None),
                Old::Unknown | Old::At(_, PairKind::Guessed) => Err(Reason::PartUnread),
                Old::At(owner, _) => Ok(Some(Param { owner, ..key })),
            };
            paired.insert(key, prior);
            let equal = || {
                let Some(before) = prior? else {
                    return Ok(false);
                };
                if !previous.next.contains_key(&before) {
                    return Ok(false);
                }
                let was = previous.destination(before)?;
                let Some(after) = self.destination(key)? else {
                    return Ok(was.is_none());
                };
                if was.is_none() || paired[&after]? != was {
                    return Ok(false);
                }
                same[&after]
            };
            let result = equal();
            same.insert(key, result);
        }
        Ok(same)
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let head = view.head();
    let work = view.work();
    let graph = Graph::build(head, work)?;
    let histories = earlier
        .iter()
        .enumerate()
        .map(|(i, base)| graph.matches(head, base, i, work))
        .collect::<Result<Vec<_>, _>>()?;
    let mut candidates = Vec::new();
    let mut suffixes = HashSet::new();
    for &key in &graph.nodes {
        let file = head
            .sources()
            .file(key.owner.file)
            .ok_or(Reason::PartUnread)?;
        if !is_changed(file) || !file.class.may_get_finding() {
            continue;
        }
        if let Ok(Some(next)) = graph.destination(key) {
            suffixes.insert(next);
        }
        candidates.push((file, key));
    }
    // Every link that can carry a parameter is represented in next.
    // Unknown links travel back to all their potential starting points.
    if view.all_files_available()
        && std::iter::once(head).chain(earlier).all(|p| {
            p.settings().gaps.is_empty()
                && p.unkept().is_empty()
                && p.records().iter().all(|r| r.gaps.is_empty())
        })
    {
        out.weighed(TRAMP);
    }
    out.looked(TRAMP, candidates.len() as u64);
    for (file, key) in candidates {
        let f = head.function(key.owner).ok_or(Reason::PartUnread)?;
        let place = Place::lines(&file.path, f.lines).named(head.name(f.name));
        let count = match graph.distance[&key] {
            Err(why) => {
                out.unknown(TRAMP, place.gap(why));
                continue;
            }
            Ok(n) if n < 3 || suffixes.contains(&key) => continue,
            Ok(n) => n,
        };
        let text = format!(
            "{} passes unchanged through {count} calls.",
            head.name(key.name)
        );
        let mut hit = Finding::new(place, text);
        for history in &histories {
            let prior = match history[&key] {
                Ok(known) => BaseMatch::from(known),
                Err(why) => BaseMatch::NotKnown(hit.place.gap(why)),
            };
            hit.at_base.push(prior);
        }
        out.finding(TRAMP, hit);
    }
    Ok(())
}
