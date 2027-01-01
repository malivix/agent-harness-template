//! Three views of the same directed type graph.
mod annotations;
mod side;
use super::members::Key;
use crate::engine::answer::{Amount, BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};
use side::{Node, Side};
use std::collections::BTreeMap;

pub(super) const H: MeasureId = MeasureId("relational-cohesion");
pub(super) const CBO: MeasureId = MeasureId("cbo");
pub(super) const BOTH: MeasureId = MeasureId("mpc-dac");

#[derive(Clone, Copy)]
enum Count {
    Neighbors,
    Sites,
    Fields,
}

impl Count {
    fn number(self, own: &Node) -> Option<u64> {
        if own.unclear {
            return None;
        }
        match self {
            Self::Neighbors
                if !own.calls_open && own.fields_gap.is_none() && own.signature_gap.is_none() =>
            {
                Some(own.neighbors.len() as u64)
            }
            Self::Sites if !own.calls_open => Some(own.sites),
            Self::Fields if own.fields_gap.is_none() => Some(own.fields),
            Self::Neighbors | Self::Sites | Self::Fields => None,
        }
    }

    fn old(self, base: &Side, id: Key, place: &Place) -> BaseValue {
        let Some(node) = base.nodes.get(&id) else {
            return if base.missing {
                BaseValue::Unknown(Reason::PartUnread)
            } else {
                BaseValue::Absent
            };
        };
        let Some(n) = self.number(node) else {
            return BaseValue::Unknown(Reason::UnclearLink);
        };
        let moved = node.place.path != place.path;
        BaseValue::Known {
            value: Value::count(n),
            pair: if moved {
                PairKind::Moved
            } else {
                PairKind::Same
            },
            path: node.place.path.clone().filter(|_| moved),
        }
    }

    fn report(self, head: &Side, bases: &[Side], out: &mut Answers<'_>) {
        let (row, label, description) = match self {
            Self::Neighbors => (CBO, "", "distinct neighboring types in either direction"),
            Self::Sites => (BOTH, "MPC", "call sites outside the type"),
            Self::Fields => (BOTH, "DAC", "fields naming another project type"),
        };
        let mut values = Vec::new();
        for (&id, node) in &head.nodes {
            let Some(n) = self.number(node) else {
                out.unresolved_item(row, node.place.gap(Reason::UnclearLink));
                continue;
            };
            let mut place = node.place.clone();
            if !label.is_empty() {
                let name = node.place.name.as_deref().unwrap_or_default();
                place = place.named(&format!("{name} {label}"));
                values.extend(Amount::Count(n).as_number());
            }
            let old = bases
                .iter()
                .map(|base| self.old(base, id, &place))
                .collect();
            out.explain(row, &place, format!("{n} {description}."));
            out.value(
                row,
                place,
                Sides {
                    head: Value::count(n),
                    bases: old,
                },
                Rests::OnPlace,
            );
        }
        if !label.is_empty() {
            out.distribution(row, label, values);
        }
    }
}

#[derive(Default)]
struct Package {
    types: u32,
    links: u64,
    unclear: bool,
}

fn packages(head: &Side, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut groups: BTreeMap<_, _> = head
        .packages
        .iter()
        .map(|dir| (dir, Package::default()))
        .collect();
    out.looked(H, groups.len() as u64);
    for node in head.nodes.values() {
        let package = node.package.as_ref().ok_or(Reason::PartUnread)?;
        let group = groups.get_mut(package).ok_or(Reason::PartUnread)?;
        group.types = group.types.checked_add(1).ok_or(Reason::TooLarge)?;
        group.unclear |= Count::Neighbors.number(node).is_none();
        for to in &node.outgoing {
            group.links += u64::from(head.nodes[to].package == node.package);
        }
    }
    for (dir, group) in groups {
        let place = Place {
            path: Some(std::sync::Arc::clone(dir)),
            ..Place::project()
        };
        if group.unclear || group.types == 0 {
            let why = if group.unclear {
                Reason::UnclearLink
            } else {
                Reason::Undefined
            };
            out.unresolved_item(H, place.gap(why));
            continue;
        }
        if group.types == 1 {
            out.informational(H, &place);
        }
        let total = Amount::Count(group.links)
            .as_number()
            .ok_or(Reason::TooLarge)?;
        let value = Value::exact(Amount::Number((total + 1.) / f64::from(group.types)));
        out.explain(
            H,
            &place,
            format!(
                "{} links among {} types. Add one to the links and divide by the types.",
                group.links, group.types
            ),
        );
        out.value(H, place, Sides::head(value), Rests::OnScope);
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|part| {
        let comparison = super::Comparison::new(part, out, [CBO, BOTH]);
        let head = Side::read(part.head(), &comparison.scopes, part.work())?;
        if out.is_due(H) {
            packages(&head, out)?;
        }
        comparison.run(part, out, Side::read, |_, answers, bases, _| {
            if answers.is_due(CBO) {
                answers.looked(CBO, head.nodes.len() as u64);
                Count::Neighbors.report(&head, bases, answers);
            }
            if answers.is_due(BOTH) {
                answers.looked(BOTH, head.nodes.len() as u64);
                Count::Sites.report(&head, bases, answers);
                Count::Fields.report(&head, bases, answers);
            }
        });
        Ok(())
    })
    .map_err(Gap::whole)
}
