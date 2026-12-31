//! Signed milliseconds per synchronous pair. No deployment assumptions.
use super::pairs::{Capacity, Pairs, Reading};
use super::{Answers, MeasureId, Model, Read, Reason, View, Work};
use crate::config::declared::{DeadlineMode, Multiplicity, Service, ServiceCall};
use crate::engine::answer::{Amount, Place, Value};

pub(super) const ROW: MeasureId = MeasureId("time-budget-inversion");

fn slack(service: &Service, call: &ServiceCall) -> Read<Value> {
    let (Some(deadline), Some(timeout), Some(tries)) =
        (service.deadline_ms, call.timeout_ms, call.attempts())
    else {
        return Err(Reason::NothingDeclared);
    };
    if deadline == 0
        || timeout == 0
        || !matches!(call.multiplicity, None | Some(Multiplicity::Count(1)))
    {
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

fn links(model: &Model, work: &Work, capacity: &mut Capacity) -> Read<Pairs> {
    let mut links = Pairs::new();
    for (id, caller) in (0u32..).zip(&model.services) {
        work.draw(1 + caller.calls.len() as u64)?;
        for call in &caller.calls {
            if call.asynchronous {
                continue;
            }
            capacity.take()?;
            let key = (caller.name.clone(), call.to.clone());
            let result = if model.by_name.contains_key(&call.to) {
                slack(caller, call)
            } else {
                Err(Reason::UnclearLink)
            };
            let place = Place::lines(&model.path, super::LineRange::one(model.lines[id as usize]))
                .named(&format!("{}->{} slack ms", caller.name, call.to));
            links
                .entry(key)
                .and_modify(|pair| pair.result = Err(Reason::UnclearLink))
                .or_insert(Reading {
                    place,
                    absent_is_zero: false,
                    result,
                    note: None,
                });
        }
    }
    Ok(links)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    super::pairs::answer(view, out, ROW, links)
}
