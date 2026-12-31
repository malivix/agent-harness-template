//! Share of decisions that ask for a new answer when a value is added.
use super::{Answers, Decision, Key, MeasureId, Place, Reason, Value, View, changed};
use crate::engine::answer::{Amount, BaseValue, Rests, Sides};
use crate::engine::facts::{ItemKind, PathClass};
use std::collections::HashMap;

pub(super) const ROW: MeasureId = MeasureId("new-variant-probe");

#[derive(Default)]
struct Fraction {
    forced: u64,
    sites: u64,
    changed: bool,
}

impl Fraction {
    fn value(&self) -> Value {
        Value::exact(Amount::Share {
            part: self.forced,
            whole: self.sites,
        })
    }
}

#[derive(Default)]
pub(super) struct Counts(HashMap<Key, Fraction>);
impl Counts {
    pub(super) fn of(view: &View<'_>, decisions: &[Decision]) -> Result<Self, Reason> {
        let mut counts = Self::default();
        for decision in decisions {
            view.work().draw(1)?;
            if decision.coverage.named.len() < 2 {
                continue;
            }
            let site = &decision.site;
            let share = counts.0.entry((site.language, site.ty)).or_default();
            share.forced += u64::from(decision.coverage.forced);
            share.sites += 1;
            share.changed |= changed::change_of(view.sources(), &site.path).is_some();
        }
        Ok(counts)
    }
}

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    decisions: &[Decision],
    bases: &[Counts],
) -> Result<(), Reason> {
    out.looked(ROW, 0);
    let current = Counts::of(view, decisions)?;
    for record in view.head().records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        view.work().draw(1 + record.items.len() as u64)?;
        for item in &record.items {
            if item.kind != ItemKind::Type {
                continue;
            }
            let key = (record.language, item.name);
            let Some(share) = current.0.get(&key) else {
                continue;
            };
            let mut sides = Sides::head(share.value());
            let mut touched = share.changed || changed::is_changed(file);
            for base in bases {
                if let Some(old) = base.0.get(&key) {
                    sides.bases.push(BaseValue::same(old.value()));
                    touched |=
                        old.changed || old.sites != share.sites || old.forced != share.forced;
                } else {
                    sides.bases.push(BaseValue::Absent);
                    touched = true;
                }
            }
            if touched {
                out.looked(ROW, 1);
                let place = Place::lines(&file.path, item.lines).named(view.head().name(item.name));
                out.value(ROW, place, sides, Rests::OnScope);
            } else {
                out.population(ROW, sides.head.amount.as_number());
            }
        }
    }
    Ok(())
}
