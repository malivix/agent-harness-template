//! Compare each member by service name, and each user, owner and table together.
use super::{Answers, Edges, MeasureId, Model, Read, Reason, SideSet, View, ownership};
use crate::engine::answer::{BaseMatch, Finding, Gap};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("service-cycles-foreign-tables");

#[derive(Default)]
pub(super) struct Snapshot {
    roots: BTreeMap<String, String>,
    pub(super) members: BTreeMap<String, Finding>,
    pub(super) tables: BTreeMap<(String, String, String), Finding>,
    pub(super) sql_gap: Option<Gap>,
}

fn read(view: &View<'_>, out: &mut Answers<'_>, side: SideSet) -> Read<Snapshot> {
    let model = Model::read(view, out, ROW, side)?;
    let graph = model.graph(view.work(), Edges::Waiting)?;
    let groups = graph.components(view.work())?;
    let mut counts = vec![0usize; groups.count as usize];
    for &group in &groups.of {
        counts[group as usize] += 1;
    }
    let mut snapshot = Snapshot::default();
    for (id, &group) in (0u32..).zip(&groups.of) {
        if counts[group as usize] > 1 {
            let hit = Finding::new(
                model.site(id, "cycle"),
                "This service can wait on a chain of calls that returns to it.",
            );
            snapshot
                .members
                .insert(model.services[id as usize].name.clone(), hit);
        }
    }
    if side == SideSet::HEAD {
        out.looked(ROW, groups.of.len() as u64);
    }
    for service in &model.services {
        if let Some(dir) = &service.sql_root {
            snapshot.roots.insert(service.name.clone(), dir.clone());
        }
    }
    if !snapshot.roots.is_empty() {
        ownership::read(view, out, side, &model, &mut snapshot)?;
    }
    Ok(snapshot)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let mut before = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        let old = if d.services.is_empty() {
            Snapshot::default()
        } else {
            read(view, out, SideSet::base(i))?
        };
        if let Some(gap) = &old.sql_gap {
            out.unknown_before(ROW, gap.clone());
        }
        before.push(old);
    }
    let head = read(view, out, SideSet::HEAD)?;
    if before.iter().any(|old| {
        old.roots
            .iter()
            .any(|(service, root)| head.roots.get(service) != Some(root))
    }) {
        out.unknown(ROW, Gap::whole(Reason::PartUnread));
    }
    if let Some(gap) = head.sql_gap {
        out.unknown(ROW, gap);
    }
    view.work()
        .draw(((head.members.len() + head.tables.len()) * (1 + before.len())) as u64)?;
    for (key, mut hit) in head.members {
        hit.at_base = before
            .iter()
            .map(|old| BaseMatch::from(old.members.contains_key(&key)))
            .collect();
        out.finding(ROW, hit);
    }
    for (key, mut hit) in head.tables {
        for old in &before {
            let seen = if old.tables.contains_key(&key) {
                BaseMatch::There
            } else if let Some(gap) = &old.sql_gap {
                BaseMatch::NotKnown(gap.clone())
            } else {
                BaseMatch::NotThere
            };
            hit.at_base.push(seen);
        }
        out.finding(ROW, hit);
    }
    Ok(())
}
