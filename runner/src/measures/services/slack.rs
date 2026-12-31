//! Signed milliseconds per synchronous pair. No deployment assumptions.
use super::{Answers, MeasureId, Model, Read, Reason, SideSet, View, Work};
use crate::config::declared::{DeadlineMode, Service, ServiceCall};
use crate::engine::answer::{Amount, BaseValue, Place, Rests, Sides, Value};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("time-budget-inversion");

fn slack(service: &Service, call: &ServiceCall) -> Read<Value> {
    let (Some(deadline), Some(timeout), Some(tries)) =
        (service.deadline_ms, call.timeout_ms, call.tries)
    else {
        return Err(Reason::NothingDeclared);
    };
    if deadline == 0 || timeout == 0 || tries == 0 {
        return Err(Reason::UnknownForm);
    }
    let wait = match (tries, call.wait_ms) {
        (1, None) => 0,
        (1, Some(n)) if n != 0 => return Err(Reason::UnknownForm),
        (_, Some(n)) => n,
        (_, None) => return Err(Reason::NothingDeclared),
    };
    // Two u64 inputs and a u32 multiplier fit in a signed 128-bit calculation.
    let used = i128::from(timeout) * i128::from(tries) + i128::from(wait);
    let remaining = i128::from(deadline) - used;
    let ms = match call.shared_deadline {
        DeadlineMode::Shared => remaining.max(0),
        DeadlineMode::PerAttempt => remaining,
    };
    let size = u64::try_from(ms.unsigned_abs()).map_err(|_size| Reason::TooLarge)?;
    if size > 1 << 53 {
        return Err(Reason::TooLarge);
    }
    let n = Amount::Count(size).as_number().ok_or(Reason::Undefined)?;
    Ok(Value::exact(Amount::Number(if ms < 0 { -n } else { n })))
}

type Links = BTreeMap<(String, String), (Place, Read<Value>)>;

fn links(model: &Model, work: &Work) -> Read<Links> {
    let mut links = Links::new();
    for (id, caller) in (0u32..).zip(&model.services) {
        work.draw(1 + caller.calls.len() as u64)?;
        for call in &caller.calls {
            if call.asynchronous {
                continue;
            }
            let key = (caller.name.clone(), call.to.clone());
            let result = if model.by_name.contains_key(&call.to) {
                slack(caller, call)
            } else {
                Err(Reason::UnclearLink)
            };
            let place = Place::lines(&model.path, super::LineRange::one(model.lines[id as usize]));
            links
                .entry(key)
                .and_modify(|pair| pair.1 = Err(Reason::UnclearLink))
                .or_insert((place, result));
        }
    }
    Ok(links)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let mut bases = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        if d.services.is_empty() {
            bases.push(Links::new());
            continue;
        }
        let old = Model::read(view, out, ROW, SideSet::base(i))?;
        bases.push(links(&old, view.work())?);
    }
    let head = Model::read(view, out, ROW, SideSet::HEAD)?;
    let now = links(&head, view.work())?;
    out.looked(ROW, now.len() as u64);
    for (key, (place, result)) in now {
        view.work().draw(1 + bases.len() as u64)?;
        let value = match result {
            Ok(value) => value,
            Err(reason) => {
                out.unresolved_item(ROW, place.gap(reason));
                continue;
            }
        };
        let mut sides = Sides::head(value);
        for older in &bases {
            sides.bases.push(match older.get(&key) {
                Some((_, Ok(previous))) => BaseValue::same(*previous),
                Some((_, Err(reason))) => BaseValue::Unknown(*reason),
                None => BaseValue::Absent,
            });
        }
        let label = format!("{}->{} slack ms", key.0, key.1);
        out.value(ROW, place.named(&label), sides, Rests::OnPlace);
    }
    Ok(())
}
