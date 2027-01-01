//! Share resolved call sites between response counts and field connections.
use super::cohesion::previous;
use super::members::{Key, Record, Types};
use crate::engine::answer::{BaseValue, Reason, Rests, Sides, Value};
use crate::engine::facts::{Link, NameId, RowRef};
use crate::engine::{CallLinks, Project, Work};
use crate::measures::{Answers, MeasureId};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) const ROW: MeasureId = MeasureId("rfc");

pub(super) struct Calls {
    pub helpers: Vec<Vec<usize>>,
    pub unclear: bool,
    extra: u64,
}
pub(super) type Groups = BTreeMap<Key, Calls>;

#[derive(Hash, Eq, PartialEq)]
enum Target<'a> {
    Here(RowRef),
    Outside(NameId, &'a [NameId]),
}

fn collect(
    project: &Project,
    links: &CallLinks,
    ty: &Record,
    work: &Work,
) -> Result<Calls, Reason> {
    let own: HashMap<_, _> = ty
        .methods
        .iter()
        .enumerate()
        .map(|(i, m)| (m.item, i))
        .collect();
    let mut helpers = vec![Vec::new(); ty.methods.len()];
    let mut extra = HashSet::new();
    let mut unclear = ty.unclear;
    for (m, called) in ty.methods.iter().zip(&mut helpers) {
        let file = m.item.file;
        let record = project.record(file).ok_or(Reason::PartUnread)?;
        let sites = links.calls_of(m.function);
        work.draw(1 + sites.len() as u64)?;
        for &row in sites {
            match links.target(RowRef { file, row }) {
                Link::Certain(at) if own.contains_key(&at) => {
                    let next = own[&at];
                    if !ty.methods[next].visible {
                        called.push(next);
                    }
                }
                Link::Certain(at) => {
                    extra.insert(Target::Here(at));
                }
                Link::Outside(package) => {
                    let names = record.calls[row as usize].callee.of(&record.callee_names);
                    work.draw(names.len() as u64)?;
                    extra.insert(Target::Outside(package, names));
                }
                Link::Local | Link::Missing | Link::Doubtful { .. } => unclear = true,
            }
        }
    }
    Ok(Calls {
        helpers,
        unclear,
        extra: extra.len() as u64,
    })
}

pub(super) fn read(project: &Project, types: &Types, work: &Work) -> Result<Groups, Reason> {
    let links = project.links(work)?;
    types
        .iter()
        .map(|(&key, ty)| Ok((key, collect(project, links, ty, work)?)))
        .collect()
}

pub(super) fn show(
    head: &Types,
    groups: &Groups,
    (bases, projects): (&[Types], &[Project]),
    work: &Work,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let old = projects
        .iter()
        .zip(bases)
        .map(|(p, types)| read(p, types, work))
        .collect::<Result<Vec<_>, _>>()?;
    out.looked(ROW, head.len() as u64);
    for (key, ty) in head {
        let Some(place) = &ty.place else { continue };
        let group = &groups[key];
        if group.unclear {
            out.unresolved_item(ROW, place.gap(Reason::UnclearLink));
            continue;
        }
        let before = bases
            .iter()
            .zip(&old)
            .map(|(types, calls)| {
                let Some(other) = types.get(key) else {
                    return BaseValue::Absent;
                };
                let prior = &calls[key];
                if prior.unclear {
                    return BaseValue::Unknown(Reason::UnclearLink);
                }
                previous(other, place, other.methods.len() as u64 + prior.extra)
            })
            .collect();
        let own = ty.methods.len() as u64;
        let extra = group.extra;
        out.explain(
            ROW,
            place,
            format!("{own} methods and {extra} distinct direct targets outside this type."),
        );
        out.value(
            ROW,
            place.clone(),
            Sides {
                head: Value::count(own + extra),
                bases: before,
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
