//! An entry generates one call. Downstream, compare totals with and without retries.
use super::pairs::{Capacity, Pairs, Reading};
use super::{Answers, Edges, MeasureId, Model, Read, Reason, View, Work};
use crate::config::declared::{Multiplicity, ServiceCall};
use crate::engine::answer::{Amount, Place, Value};

pub(super) const ROW: MeasureId = MeasureId("retry-amplification");

#[derive(Clone, Copy, Default)]
pub(super) struct Load {
    pub(super) unbounded: bool,
    plain: u64,
    initial: u64,
    extra: u64,
}

impl Load {
    pub(super) fn empty(self) -> bool {
        self.plain == 0 && !self.unbounded
    }
    pub(super) fn total(self) -> Read<u64> {
        if self.unbounded {
            return Err(Reason::UnknownForm);
        }
        self.initial.checked_add(self.extra).ok_or(Reason::TooLarge)
    }
    fn add(
        mut self,
        parent: Self,
        call: &ServiceCall,
        budget: Option<u64>,
        default: Option<u32>,
    ) -> Read<Self> {
        let tries = call.attempts().ok_or(Reason::UnknownForm)?;
        let n = match &call.multiplicity {
            None => u64::from(default.ok_or(Reason::NothingDeclared)?),
            Some(Multiplicity::Count(count)) => u64::from(*count),
            Some(Multiplicity::Label(label)) if label == "unbounded" => {
                self.unbounded = true;
                return Ok(self);
            }
            Some(Multiplicity::Label(_)) => return Err(Reason::UnknownForm),
        };
        if n == 0 {
            return Err(Reason::UnknownForm);
        }
        if parent.unbounded || self.unbounded {
            self.unbounded = true;
            return Ok(self);
        }
        let plain = parent.plain.checked_mul(n).ok_or(Reason::TooLarge)?;
        let first = parent.total()?.checked_mul(n).ok_or(Reason::TooLarge)?;
        self.plain = self.plain.checked_add(plain).ok_or(Reason::TooLarge)?;
        self.initial = self.initial.checked_add(first).ok_or(Reason::TooLarge)?;
        // A cap applies once across all incoming edges. Prior retries have
        // already created extra invocations, each with its own first attempt.
        let extra = u128::from(self.extra) + u128::from(first) * u128::from(tries - 1);
        let capped = budget.map_or(extra, |max| extra.min(u128::from(max)));
        self.extra = u64::try_from(capped).map_err(|_size| Reason::TooLarge)?;
        Ok(self)
    }
    fn ratio(self) -> Read<Value> {
        let total = self.total()?;
        if total > 1 << 53 || self.plain == 0 {
            return Err(Reason::TooLarge);
        }
        let n = Amount::Count(total).as_number().ok_or(Reason::Undefined)?;
        let d = Amount::Count(self.plain)
            .as_number()
            .ok_or(Reason::Undefined)?;
        Ok(Value::exact(Amount::Number(n / d)))
    }
}

pub(super) fn propagate(
    model: &Model,
    groups: &[Vec<usize>],
    entry: usize,
    work: &Work,
    default: Option<u32>,
) -> Read<Vec<Read<Load>>> {
    work.draw(model.services.len() as u64)?;
    let mut loads = vec![Ok(Load::default()); model.services.len()];
    loads[entry] = Ok(Load {
        unbounded: false,
        plain: 1,
        initial: 1,
        extra: 0,
    });
    for group in groups.iter().rev() {
        work.draw(group.len() as u64)?;
        if group.iter().all(|&id| loads[id].is_ok_and(Load::empty)) {
            continue;
        }
        for &id in group {
            let service = &model.services[id];
            work.draw(1 + service.calls.len() as u64)?;
            if group.len() > 1 || service.calls.iter().any(|c| c.to == service.name) {
                loads[id] = Err(Reason::UnknownForm);
            }
            let parent = loads[id];
            for call in &service.calls {
                let dest = model.by_name[&call.to] as usize;
                let cap = model.services[dest].retry_budget;
                let current = loads[dest];
                // One proven unbounded path suffices even if another path
                // cannot be counted. The retry ratio remains unknown.
                if current.is_ok_and(|l| l.unbounded) {
                    continue;
                }
                let next =
                    parent.and_then(|p| current.unwrap_or_default().add(p, call, cap, default));
                if current.is_ok() || next.is_ok_and(|l| l.unbounded) {
                    loads[dest] = next;
                }
            }
        }
    }
    Ok(loads)
}

pub(super) fn groups(model: &Model, work: &Work) -> Read<Vec<Vec<usize>>> {
    let graph = model.graph(work, Edges::All)?;
    let components = graph.components(work)?;
    let mut groups = vec![Vec::new(); components.count as usize];
    for (id, &group) in components.of.iter().enumerate() {
        groups[group as usize].push(id);
    }
    Ok(groups)
}

fn totals(model: &Model, work: &Work, capacity: &mut Capacity) -> Read<Pairs> {
    if !model.services.iter().any(|s| s.entry) {
        return if model.side == super::SideSet::HEAD {
            Err(Reason::NothingDeclared)
        } else {
            Ok(Pairs::new())
        };
    }
    let groups = groups(model, work)?;
    let mut result = Pairs::new();
    for (entry, service) in model.services.iter().enumerate().filter(|(_, s)| s.entry) {
        let loads = propagate(model, &groups, entry, work, Some(1))?;
        for (id, load) in (0u32..).zip(loads) {
            if load.is_ok_and(|l| l.empty() || id as usize == entry) {
                continue;
            }
            capacity.take()?;
            let name = &model.services[id as usize].name;
            let key = (service.name.clone(), name.clone());
            work.draw(32 + (name.len() + service.name.len()) as u64)?;
            let label = format!("{}->{name} retries", service.name);
            let place = Place::lines(&model.path, super::LineRange::one(model.lines[id as usize]))
                .named(&label);
            let ratio = load.and_then(Load::ratio);
            let above = ratio.is_ok_and(|v| v.amount.as_number().is_some_and(|n| n > 3.0));
            let note = (above && model.services[id as usize].retry_budget.is_none()).then_some(
                "Retries can more than triple the calls here. Is there a shared retry budget?",
            );
            result.insert(
                key,
                Reading {
                    place,
                    absent_is_zero: false,
                    result: ratio,
                    note,
                },
            );
        }
    }
    Ok(result)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    super::pairs::answer(view, out, ROW, totals)
}
#[cfg(test)]
mod tests {
    use super::{Capacity, Model, Reason, Work, totals};
    use crate::engine::facts::{FactSet, SideSet};
    use std::{fmt::Write as _, path::Path, sync::Arc};

    #[test]
    fn unrelated_project_size_cannot_buy_unlimited_pairs() {
        let mut model = Model {
            side: SideSet::HEAD,
            path: Arc::from(Path::new("harness/declared.toml")),
            services: Vec::new(),
            lines: Vec::new(),
            by_name: std::collections::HashMap::new(),
        };
        for id in 0..200u32 {
            let name = format!("s{id}");
            let mut section = format!("name='{name}'\nentry=true\n");
            if id > 0 {
                write!(section, "calls=[{{to='s{}',tries=1}}]", id - 1).unwrap();
            }
            model.by_name.insert(name, id);
            model.lines.push(id + 1);
            model.services.push(toml::from_str(&section).unwrap());
        }
        let work = Work::new(1_000_000_000, None, FactSet::ALL);
        let mut capacity = Capacity::new();
        let head = totals(&model, &work, &mut capacity).unwrap();
        assert_eq!(head.len(), 19900);
        model.side = SideSet::base(0);
        let base = totals(&model, &work, &mut capacity);
        assert!(matches!(base, Err(Reason::TooLarge)));
    }
}
