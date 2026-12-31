//! A cut vertex is a logical dependency, independent of how many copies exist.
use super::{Answers, Graph, MeasureId, Model, Read, Reason, SideSet, View, Work};
use crate::config::declared::ServiceRole;
use crate::engine::{
    BitSet,
    answer::{BaseMatch, Finding, Gap},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("single-points-of-failure");

#[derive(Default)]
struct Snapshot {
    starts: BTreeSet<String>,
    zones: BTreeMap<String, Option<u32>>,
    hits: BTreeMap<String, Finding>,
}

fn critical(model: &Model, starts: &[u32], work: &Work) -> Read<(BitSet, BitSet)> {
    let (graph, missing) = model.required(work, |s| s.role != ServiceRole::Development)?;
    let active = graph.reach_from(starts, work)?;
    let count = u32::try_from(model.services.len()).map_err(|_size| Reason::TooLarge)?;
    let mut edges = Vec::new();
    work.draw(u64::from(count))?;
    for id in active.iter() {
        if missing.contains(id) {
            return Err(Reason::UnclearLink);
        }
        let targets = graph.targets(id);
        work.draw(targets.len() as u64)?;
        edges.extend(targets.iter().map(|&to| (id, to)));
    }
    // Every target of a reached service is also reachable. Incoming edges
    // from unrelated callers must not change this undirected subgraph.
    let points = Graph::from_edges(count, &edges)?.articulation(work)?;
    Ok((active, points))
}

fn read(view: &View<'_>, out: &mut Answers<'_>, side: SideSet) -> Read<Snapshot> {
    let model = Model::read(view, out, ROW, side)?;
    let mut snapshot = Snapshot::default();
    let mut starts = Vec::new();
    for (id, s) in (0u32..).zip(&model.services) {
        if s.role == ServiceRole::Critical {
            starts.push(id);
            snapshot.starts.insert(s.name.clone());
        }
    }
    if starts.is_empty() {
        return if side == SideSet::HEAD {
            Err(Reason::NothingDeclared)
        } else {
            Ok(snapshot)
        };
    }
    let (active, points) = critical(&model, &starts, view.work())?;
    if side == SideSet::HEAD {
        out.looked(ROW, active.len());
    }
    for id in active.iter() {
        let service = &model.services[id as usize];
        let replicas = service.replicas.unwrap_or(1);
        if replicas == 0 || service.zones.is_some_and(|n| n == 0 || n > replicas) {
            return Err(Reason::UnknownForm);
        }
        if service.stateful {
            snapshot.zones.insert(service.name.clone(), service.zones);
        }
        let state = service.stateful && (replicas == 1 || service.zones == Some(1));
        let message = match (points.contains(id), state) {
            (true, true) => {
                "Removing this service separates a critical path. Its state also depends on one replica or zone."
            }
            (true, false) => {
                "Removing this service separates a critical path in the declared model."
            }
            (false, true) => "A critical path needs state held in one replica or zone.",
            (false, false) => continue,
        };
        let hit = Finding::new(model.site(id, "dependency"), message);
        snapshot.hits.insert(service.name.clone(), hit);
    }
    Ok(snapshot)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let head = read(view, out, SideSet::HEAD)?;
    let mut bases = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        let old = if d.services.is_empty() {
            Snapshot::default()
        } else {
            read(view, out, SideSet::base(i))?
        };
        view.work()
            .draw((old.starts.len() + old.zones.len() + head.hits.len()) as u64)?;
        let lost_zones = old
            .zones
            .iter()
            .any(|(name, count)| count.is_some() && head.zones.get(name) == Some(&None));
        if lost_zones || !old.starts.is_subset(&head.starts) {
            out.unknown(ROW, Gap::whole(Reason::PartUnread));
        }
        bases.push(old);
    }
    for (name, mut hit) in head.hits {
        hit.at_base = bases
            .iter()
            .map(|old| BaseMatch::from(old.hits.contains_key(&name)))
            .collect();
        out.finding(ROW, hit);
    }
    Ok(())
}
