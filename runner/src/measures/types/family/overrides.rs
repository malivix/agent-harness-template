//! A method must replace a visible implementation, including one inherited indirectly.
use super::REFUSED;
use super::graph::{Family, Kind};
use crate::engine::Work;
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::NameId;
use crate::measures::Answers;
use std::collections::HashSet;

/// Stop at the first definition on each branch. The same definition
/// reached twice in a diamond is still one. Competing definitions stay open.
fn inherited(graph: &Family, i: usize, name: NameId, work: &Work) -> Result<Option<bool>, Reason> {
    let class = &graph.classes[i];
    let mut todo: Vec<_> = class.parents.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut found = None;
    if class.depth.is_none() {
        return Ok(None);
    }
    while let Some(j) = todo.pop() {
        if j == i {
            return Ok(None);
        }
        if !seen.insert(j) {
            continue;
        }
        let other = &graph.classes[j];
        work.draw(1 + other.parents.len() as u64)?;
        if other.duplicate {
            return Ok(None);
        }
        if let Some(method) = other.methods.get(&name) {
            if found.is_some() || method.kind == Kind::Unclear {
                return Ok(None);
            }
            found = Some(method.kind == Kind::Concrete);
        } else if other.open || other.depth.is_none() {
            return Ok(None);
        } else {
            todo.extend(&other.parents);
        }
    }
    Ok(Some(found.unwrap_or(false)))
}

fn previous(
    base: &Family,
    at: Option<usize>,
    name: NameId,
    place: &Place,
    work: &Work,
) -> Result<BaseMatch, Reason> {
    let unknown = || BaseMatch::NotKnown(place.gap(Reason::UnclearLink));
    let Some(i) = at else {
        return Ok(if base.missing {
            unknown()
        } else {
            BaseMatch::NotThere
        });
    };
    let class = &base.classes[i];
    if class.depth.is_none() {
        return Ok(unknown());
    }
    let Some(method) = class.methods.get(&name) else {
        return Ok(BaseMatch::NotThere);
    };
    match method.kind {
        Kind::Concrete | Kind::Abstract => Ok(BaseMatch::NotThere),
        Kind::Unclear => Ok(unknown()),
        Kind::Empty => Ok(inherited(base, i, name, work)?.map_or_else(unknown, BaseMatch::from)),
    }
}

pub(super) fn show(
    head: &Family,
    bases: &[Family],
    work: &Work,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    out.looked(REFUSED, head.classes.len() as u64);
    for (key, &i) in &head.keys {
        for (&name, method) in &head.classes[i].methods {
            let place = &method.place;
            if method.kind == Kind::Unclear {
                out.unresolved_item(REFUSED, place.gap(Reason::UnclearLink));
                continue;
            }
            if method.kind != Kind::Empty {
                continue;
            }
            let Some(real) = inherited(head, i, name, work)? else {
                out.unresolved_item(REFUSED, place.gap(Reason::UnclearLink));
                continue;
            };
            if !real {
                continue;
            }
            let mut finding = Finding::new(
                place.clone(),
                "The parent implements this method. Is the empty or throwing override intentional?",
            );
            finding.links.certain = 1;
            finding.at_base = bases
                .iter()
                .map(|base| previous(base, base.keys.get(key).copied(), name, place, work))
                .collect::<Result<_, _>>()?;
            out.finding(REFUSED, finding);
        }
    }
    Ok(())
}
