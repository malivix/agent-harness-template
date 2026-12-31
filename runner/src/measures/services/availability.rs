//! An offline probability model. Count a shared dependency only once.
mod range;
use super::{Answers, Graph, MeasureId, Model, Read, Reason, Service, SideSet, View, Work};
use crate::engine::{
    BitSet,
    answer::{Amount, BaseValue, Bound, Gap, Rests, Sides, Value},
};
use range::Range;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("availability-bound");

struct Required {
    model: Model,
    graph: Graph,
    missing: BitSet,
}

impl Required {
    fn read(view: &View<'_>, out: &mut Answers<'_>, side: SideSet) -> Read<Self> {
        let model = Model::read(view, out, ROW, side)?;
        let mut edges = Vec::new();
        let mut missing = BitSet::default();
        for (i, s) in (0u32..).zip(&model.services) {
            view.work().draw(1 + s.calls.len() as u64)?;
            for call in s.calls.iter().filter(|c| !c.optional) {
                if let Some(&j) = model.by_name.get(&call.to) {
                    edges.push((i, j));
                } else {
                    missing.insert(i);
                }
            }
        }
        let count = u32::try_from(model.services.len()).map_err(|_size| Reason::TooLarge)?;
        Ok(Self {
            model,
            graph: Graph::from_edges(count, &edges)?,
            missing,
        })
    }
    fn members(&self, id: u32, work: &Work) -> Read<BTreeSet<&str>> {
        let reached = self.graph.reach_from(&[id], work)?;
        work.draw(self.model.services.len() as u64)?;
        let mut names = BTreeSet::new();
        for index in reached.iter() {
            if self.missing.contains(index) {
                return Err(Reason::UnclearLink);
            }
            names.insert(self.model.services[index as usize].name.as_str());
        }
        Ok(names)
    }
    fn value(
        &self,
        entry: &str,
        names: &BTreeSet<&str>,
        goal: Option<f64>,
    ) -> Read<(Value, Range)> {
        let mut range = Range::ONE;
        let mut total = 1.0;
        for &name in names {
            let service = &self.model.services[self.model.by_name[name] as usize];
            let share = service.availability.ok_or(Reason::NothingDeclared)?;
            let copies = if name == entry { 1 } else { copies(service)? };
            range = range.and(Range::any(share, copies));
            // 1 - (1 - share)^n without subtracting nearly equal numbers.
            total *= if copies == 1 {
                share
            } else {
                -(f64::from(copies) * (-share).ln_1p()).exp_m1()
            };
        }
        if !total.is_normal() {
            return Err(Reason::Undefined);
        }
        let mut value = Value::exact(Amount::Number(total));
        if names.len() > 1 && goal.is_some_and(|minimum| range.uncertain(minimum)) {
            value.bound = Bound::Estimate;
        }
        Ok((value, range))
    }
}

fn copies(s: &Service) -> Read<u32> {
    match (s.replicas.unwrap_or(1), s.independent_replicas) {
        (0, _) => Err(Reason::UnknownForm),
        (1, _) | (_, Some(false)) => Ok(1),
        (_, None) => Err(Reason::NothingDeclared),
        (n, Some(true)) => Ok(n),
    }
}

type Goals = BTreeMap<String, f64>;
fn targets(declared: &crate::config::declared::Declared, work: &Work) -> Read<Goals> {
    work.draw(declared.limits.len() as u64)?;
    let mut goals = BTreeMap::new();
    for limit in declared.limits.iter().filter(|l| l.row == ROW.0) {
        if limit.unit != "share" || !(limit.value > 0.0 && limit.value <= 1.0) {
            return Err(Reason::UnknownForm);
        }
        // Each lower bound must hold. The merged declarations can include
        // different earlier values for the same key.
        goals
            .entry(limit.place.clone())
            .and_modify(|v: &mut f64| *v = v.max(limit.value))
            .or_insert(limit.value);
    }
    Ok(goals)
}

fn target(name: &str, merged: &Goals, bases: &[Goals]) -> Option<f64> {
    let lookup = |g: &Goals| g.get(name).or_else(|| g.get("*")).copied();
    bases
        .iter()
        .filter_map(lookup)
        .reduce(f64::max)
        .or_else(|| lookup(merged))
}

fn earlier(
    bases: &[Option<Required>],
    name: &str,
    mut added: BTreeSet<&str>,
    current: (Value, Range),
    work: &Work,
) -> Read<(Vec<BaseValue>, bool)> {
    let mut values = Vec::new();
    if bases.is_empty() {
        added.clear();
    }
    for old in bases {
        let Some((before, id)) = old
            .as_ref()
            .and_then(|b| Some((b, *b.model.by_name.get(name)?)))
            .filter(|(b, id)| b.model.services[*id as usize].entry)
        else {
            added.clear();
            values.push(BaseValue::Absent);
            continue;
        };
        match before.members(id, work) {
            Err(Reason::UnclearLink) => {
                added.clear();
                values.push(BaseValue::Unknown(Reason::UnclearLink));
            }
            Err(reason) => return Err(reason),
            Ok(names) => {
                for item in &names {
                    added.remove(*item);
                }
                values.push(before.value(name, &names, None).map_or_else(
                    BaseValue::Unknown,
                    |(mut prior, interval)| {
                        if prior.amount != current.0.amount && interval.overlaps(current.1) {
                            prior.bound = Bound::Estimate;
                        }
                        BaseValue::same(prior)
                    },
                ));
            }
        }
    }
    Ok((values, !added.is_empty()))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let goals = targets(view.declared()?, view.work())?;
    let mut previous_goals = Vec::new();
    let head = Required::read(view, out, SideSet::HEAD)?;
    let mut bases = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        previous_goals.push(targets(d, view.work())?);
        bases.push(if d.services.is_empty() {
            None
        } else {
            Some(Required::read(view, out, SideSet::base(i))?)
        });
    }
    for name in goals.keys().filter(|n| n.as_str() != "*") {
        if !head
            .model
            .by_name
            .get(name)
            .is_some_and(|&id| head.model.services[id as usize].entry)
        {
            out.unresolved_item(ROW, Gap::file(&head.model.path, Reason::UnclearLink));
        }
    }
    let mut examined = 0;
    for (id, s) in (0u32..).zip(&head.model.services).filter(|(_, s)| s.entry) {
        examined += 1;
        let place = head.model.site(id, "availability");
        let members = match head.members(id, view.work()) {
            Ok(names) => names,
            Err(Reason::UnclearLink) => {
                out.unresolved_item(ROW, place.gap(Reason::UnclearLink));
                continue;
            }
            Err(reason) => return Err(reason),
        };
        let goal = target(&s.name, &goals, &previous_goals);
        let (value, range) = match head.value(&s.name, &members, goal) {
            Ok(value) => value,
            Err(reason) => {
                out.unresolved_item(ROW, place.gap(reason));
                continue;
            }
        };
        let (previous, added) = earlier(&bases, &s.name, members, (value, range), view.work())?;
        let mut sides = Sides::head(value);
        sides.bases = previous;
        if let Some(minimum) = goal {
            if value.bound == Bound::Estimate {
                out.explain(
                    ROW,
                    &place,
                    "Rounding can change the comparison with the target.".to_owned(),
                );
            }
            out.minimum(ROW, &place, minimum);
        } else {
            out.informational_by_default(ROW, &place);
            if added {
                out.explain(
                    ROW,
                    &place,
                    "A new service is required. What availability must this entry meet?".to_owned(),
                );
            }
        }
        out.value(ROW, place, sides, Rests::OnPlace);
    }
    if examined == 0 {
        return Err(Reason::NothingDeclared);
    }
    out.looked(ROW, examined);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn differing_earlier_targets_do_not_erase_a_separate_goal() {
        let declared=toml::from_str::<crate::config::declared::Declared>(
            "[[limit]]\nrow='availability-bound'\nplace='a'\nunit='share'\nvalue=0.9\n[[limit]]\nrow='availability-bound'\nplace='a'\nunit='share'\nvalue=0.8\n[[limit]]\nrow='availability-bound'\nplace='b'\nunit='share'\nvalue=0.7\n"
        ).unwrap();
        let work = super::Work::new(1000, None, crate::engine::facts::FactSet::ALL);
        let merged = super::targets(&declared, &work).unwrap();
        assert_eq!(merged.get("a"), Some(&0.9));
        assert_eq!(merged.get("b"), Some(&0.7));
    }

    use super::target;
    use std::collections::BTreeMap;
    #[test]
    fn a_named_goal_from_one_base_cannot_loosen_another_bases_wildcard() {
        let all = BTreeMap::from([("*".to_owned(), 0.999)]);
        let named = BTreeMap::from([("a".to_owned(), 0.9)]);
        let merged = BTreeMap::from([("*".to_owned(), 0.999), ("a".to_owned(), 0.9)]);
        assert_eq!(target("a", &merged, &[named, all]), Some(0.999));
        assert_eq!(
            target("a", &merged, std::slice::from_ref(&merged)),
            Some(0.9)
        );
    }
}
