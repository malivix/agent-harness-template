//! Class inheritance and the methods a subclass leaves unimplemented.
mod body;
pub(super) mod design;
mod graph;
mod overrides;
use super::members::Key;
use crate::engine::answer::{Amount, BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};
pub(super) use body::notes;
use graph::{Class, Family};

pub(super) const SIZE: MeasureId = MeasureId("dit-noc");
pub(super) const REFUSED: MeasureId = MeasureId("refused-inheritance");

#[derive(Clone, Copy)]
enum Metric {
    Depth,
    Children,
}
impl Metric {
    fn number(self, own: &Class) -> Option<u64> {
        if own.duplicate {
            return None;
        }
        match self {
            Self::Depth => own.depth.map(u64::from),
            Self::Children => Some(own.children.len() as u64),
        }
    }

    fn old(self, base: &Family, id: Key, here: &Place) -> BaseValue {
        let Some(&i) = base.keys.get(&id) else {
            return if base.missing {
                BaseValue::Unknown(Reason::PartUnread)
            } else {
                BaseValue::Absent
            };
        };
        let class = &base.classes[i];
        let Some(count) = self.number(class) else {
            return BaseValue::Unknown(Reason::UnclearLink);
        };
        if class.place.path == here.path {
            return BaseValue::same(Value::count(count));
        }
        BaseValue::Known {
            value: Value::count(count),
            pair: PairKind::Moved,
            path: class.place.path.clone(),
        }
    }

    fn show(self, head: &Family, bases: &[Family], out: &mut Answers<'_>) {
        let (label, what) = match self {
            Self::Depth => ("DIT", "steps on the longest path to a root"),
            Self::Children => ("NOC", "direct subclasses"),
        };
        let mut values = Vec::new();
        for (&key, &i) in &head.keys {
            let class = &head.classes[i];
            let Some(number) = self.number(class) else {
                out.unresolved_item(SIZE, class.place.gap(Reason::UnclearLink));
                continue;
            };
            let name = class.place.name.as_deref().unwrap_or_default();
            let at = class.place.clone().named(&format!("{name} {label}"));
            let old = bases.iter().map(|base| self.old(base, key, &at)).collect();
            values.extend(Amount::Count(number).as_number());
            let caveat = if class.depth.is_none() {
                " Depth unknown because a parent could not be followed."
            } else {
                ""
            };
            out.explain(SIZE, &at, format!("{number} {what}.{caveat}"));
            out.value(
                SIZE,
                at,
                Sides {
                    head: Value::count(number),
                    bases: old,
                },
                Rests::OnPlace,
            );
        }
        out.distribution(SIZE, label, values);
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|part| {
        let comparison = super::Comparison::new(part, out, [SIZE, REFUSED]);
        let head = Family::read(part.head(), &comparison.scopes, part.work())?;
        comparison.run(part, out, Family::read, |current, result, bases, _| {
            if result.is_due(SIZE) {
                result.looked(SIZE, head.classes.len() as u64);
                for metric in [Metric::Depth, Metric::Children] {
                    metric.show(&head, bases, result);
                }
            }
            if result.is_due(REFUSED) {
                let report =
                    current.remaining(|local| overrides::show(&head, bases, local.work(), result));
                if let Err(why) = report {
                    result.unknown(REFUSED, Gap::whole(why));
                } else if current.all_files_available()
                    && head.complete()
                    && bases.iter().all(Family::complete)
                {
                    // The only links used by this row are the class edges and
                    // override targets checked above. A dynamic call inside
                    // a real body cannot turn that body into an empty one.
                    result.weighed(REFUSED);
                }
            }
        });
        Ok(())
    })
    .map_err(Gap::whole)
}

fn private_python(name: &str) -> bool {
    name.starts_with("__") && !name.ends_with("__")
}
