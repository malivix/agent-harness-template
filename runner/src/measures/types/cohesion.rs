//! Two different questions about the fields shared by a type's methods.
use super::members::{self, Key, Record, Types};
use crate::engine::answer::{Amount, BaseValue, Gap, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::{BitSet, Work};
use crate::measures::shape::types::Scopes;
use crate::measures::{Answers, MeasureId, View};
use std::collections::HashMap;

pub(super) const PAIRS: MeasureId = MeasureId("lcom1");
pub(super) const NORMAL: MeasureId = MeasureId("lcom-henderson-sellers");

fn pairs(ty: &Record, work: &Work) -> Result<(u64, u64), Reason> {
    let count = u32::try_from(ty.fields.len()).map_err(|_overflow| Reason::TooLarge)?;
    let m = ty.methods.len() as u64;
    let all = m.saturating_mul(m.saturating_sub(1)) / 2;
    if all == 0 || count == 0 {
        return Ok((all, 0));
    }
    let words = u64::from(count.div_ceil(64));
    work.draw((all + m).saturating_mul(words))?;
    let fields: HashMap<_, _> = ty.fields.keys().copied().zip(0..).collect();
    let mut previous = Vec::new();
    let mut together = 0;
    for method in &ty.methods {
        let mut bits = BitSet::with_room(count);
        for name in method {
            if let Some(&n) = fields.get(name) {
                bits.insert(n);
            }
        }
        for other in &previous {
            together += u64::from(bits.intersects(other));
        }
        previous.push(bits);
    }
    Ok((all - together, together))
}

fn old(base: &Types, key: &Key, place: &Place, work: &Work) -> Result<BaseValue, Reason> {
    let Some(ty) = base.get(key) else {
        return Ok(BaseValue::Absent);
    };
    if ty.unclear {
        return Ok(BaseValue::Unknown(Reason::UnclearLink));
    }
    let (p, q) = pairs(ty, work)?;
    let path = ty.place.as_ref().and_then(|at| at.path.clone());
    let moved = place.path != path;
    Ok(BaseValue::Known {
        value: Value::count(p.saturating_sub(q)),
        pair: if moved {
            PairKind::Moved
        } else {
            PairKind::Same
        },
        path: path.filter(|_| moved),
    })
}

fn show_pairs(
    head: &Types,
    bases: &[Types],
    work: &Work,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    out.looked(PAIRS, head.len() as u64);
    for (key, ty) in head {
        let Some(place) = &ty.place else {
            continue;
        };
        if ty.unclear {
            out.unresolved_item(PAIRS, place.gap(Reason::UnclearLink));
            continue;
        }
        let (p, q) = pairs(ty, work)?;
        let before = bases
            .iter()
            .map(|base| old(base, key, place, work))
            .collect::<Result<Vec<_>, _>>()?;
        let sides = Sides {
            head: Value::count(p.saturating_sub(q)),
            bases: before,
        };
        out.explain(
            PAIRS,
            place,
            format!("{p} method pairs use separate fields and {q} share a field."),
        );
        out.value(PAIRS, place.clone(), sides, Rests::OnPlace);
    }
    Ok(())
}

fn normalized(head: &Types, out: &mut Answers<'_>) -> Result<(), Reason> {
    out.looked(NORMAL, head.len() as u64);
    for ty in head.values() {
        let Some(place) = &ty.place else {
            continue;
        };
        let m = u32::try_from(ty.methods.len()).map_err(|_overflow| Reason::TooLarge)?;
        let a = u32::try_from(ty.fields.len()).map_err(|_overflow| Reason::TooLarge)?;
        if ty.unclear || m < 2 || a == 0 {
            let why = if ty.unclear {
                Reason::UnclearLink
            } else {
                Reason::Undefined
            };
            out.unresolved_item(NORMAL, place.gap(why));
            continue;
        }
        let mut uses = HashMap::<_, u32>::new();
        for field in ty.methods.iter().flatten() {
            *uses.entry(*field).or_default() += 1;
        }
        let mut total = 0.0;
        let mut private_unused = false;
        for (name, &private) in &ty.fields {
            let n = uses.get(name).copied().unwrap_or_default();
            private_unused |= private && n == 0;
            total += f64::from(n);
        }
        let mean = total / f64::from(a);
        let value = (f64::from(m) - mean) / f64::from(m - 1);
        if value > 1.0 && !private_unused {
            out.informational(NORMAL, place);
        }
        let text = format!(
            "{m} methods, {a} fields, {mean:.4} methods per field. ({m} - {mean:.4}) / ({m} - 1)."
        );
        out.explain(NORMAL, place, text);
        let sides = Sides::head(Value::exact(Amount::Number(value)));
        out.value(NORMAL, place.clone(), sides, Rests::OnPlace);
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let old = if out.is_due(PAIRS) {
            view.bases()
        } else {
            Ok(&[][..])
        };
        let scopes = Scopes::new(view, old.map_or(0, <[crate::engine::Project]>::len));
        let head = members::read(view.head(), &scopes, view.work())?;
        if out.is_due(NORMAL) {
            normalized(&head, out)?;
        }
        if out.is_due(PAIRS) {
            let compare = |part: &View<'_>| {
                let projects = old?;
                if projects.is_empty() {
                    return Err(Reason::NoMergeBase);
                }
                let bases = projects
                    .iter()
                    .map(|p| members::read(p, &scopes, part.work()))
                    .collect::<Result<Vec<_>, _>>()?;
                show_pairs(&head, &bases, part.work(), out)
            };
            if let Err(why) = view.remaining(compare) {
                out.unknown(PAIRS, Gap::whole(why));
            }
        }
        Ok(())
    })
    .map_err(Gap::whole)
}
