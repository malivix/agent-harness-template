//! Arithmetic on declared per-call prices, with no external lookups.
use super::pairs::{Capacity, Pairs, Reading};
use super::retries::{self, Load};
use super::{Answers, MeasureId, Model, Read, Reason, SideSet, View, Work};
use crate::config::declared::ServicePrice;
use crate::engine::answer::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("worst-case-bill");

#[derive(Clone, Copy)]
enum Charge {
    Finite(u64),
    Unbounded,
}

impl Charge {
    fn add(sum: Read<Self>, load: Read<Load>, price: &ServicePrice) -> Read<Self> {
        if matches!(sum, Ok(Self::Unbounded)) {
            return sum;
        }
        if price.unit.as_deref() != Some("call") {
            return Err(Reason::UnknownForm);
        }
        if price.micros == 0 {
            return sum;
        }
        let count = load?;
        if count.unbounded {
            return Ok(Self::Unbounded);
        }
        let Self::Finite(total) = sum? else {
            return sum;
        };
        count
            .total()?
            .checked_mul(price.micros)
            .and_then(|n| total.checked_add(n))
            .map(Self::Finite)
            .ok_or(Reason::TooLarge)
    }
}

type Prior<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;
type Sums<'a> = BTreeMap<&'a str, Read<Charge>>;

fn missing<'a>(sums: &mut Sums<'a>, codes: &BTreeSet<&'a str>, work: &Work) -> Read<()> {
    work.draw(codes.len() as u64)?;
    for &code in codes {
        let sum = sums.entry(code).or_insert(Err(Reason::NothingDeclared));
        if !matches!(sum, Ok(Charge::Unbounded)) {
            *sum = Err(Reason::NothingDeclared);
        }
    }
    Ok(())
}

fn currency(price: &ServicePrice) -> Option<&str> {
    let code = price.currency.as_str();
    (code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())).then_some(code)
}

fn charges<'m>(
    model: &'m Model,
    loads: Vec<Read<Load>>,
    prior: &Prior<'m>,
    work: &Work,
) -> Read<Sums<'m>> {
    let mut sums = BTreeMap::new();
    let mut invalid = false;
    for (service, load) in model.services.iter().zip(loads) {
        if load.is_ok_and(Load::empty) {
            continue;
        }
        let price = service.price.as_ref();
        let Some((price, code)) = price.and_then(|p| currency(p).map(|c| (p, c))) else {
            invalid |= price.is_some();
            if model.side == SideSet::HEAD
                && let Some(codes) = prior.get(service.name.as_str())
            {
                missing(&mut sums, codes, work)?;
            }
            continue;
        };
        work.draw(16)?;
        let sum = sums.entry(code).or_insert(Ok(Charge::Finite(0)));
        *sum = Charge::add(*sum, load, price);
    }
    if invalid {
        // A charge with no currency could belong to any finite sum here.
        sums.retain(|_, sum| matches!(sum, Ok(Charge::Unbounded)));
        sums.insert("", Err(Reason::UnknownForm));
    }
    Ok(sums)
}

fn totals(model: &Model, work: &Work, capacity: &mut Capacity, prior: &Prior<'_>) -> Read<Pairs> {
    let mut result = Pairs::new();
    let groups = retries::groups(model, work)?;
    for (entry, service) in (0u32..).zip(&model.services).filter(|(_, s)| s.entry) {
        let loads = retries::propagate(model, &groups, entry as usize, work, None)?;
        for (code, sum) in charges(model, loads, prior, work)? {
            if code.is_empty() {
                capacity.take()?;
                super::pairs::unknown_target(
                    &mut result,
                    &service.name,
                    model.site(entry, "currency"),
                );
                continue;
            }
            let mut record = |unit: &str, amount: Read<u64>| -> Read<()> {
                capacity.take()?;
                work.draw(32 + service.name.len() as u64)?;
                let label = format!("{code} {unit}");
                let place = model.site(entry, &label);
                result.insert(
                    (service.name.clone(), label),
                    Reading {
                        place,
                        absent_is_zero: unit == "unbounded",
                        result: amount.map(Value::count),
                        note: None,
                    },
                );
                Ok(())
            };
            match sum {
                Ok(Charge::Finite(n)) => record("micros", Ok(n))?,
                Err(reason) if model.side != SideSet::HEAD => record("micros", Err(reason))?,
                _ => {}
            }
            record(
                "unbounded",
                sum.map(|s| u64::from(matches!(s, Charge::Unbounded))),
            )?;
        }
    }
    if result.is_empty() && model.side == SideSet::HEAD {
        return Err(Reason::NothingDeclared);
    }
    Ok(result)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Read<()> {
    let mut priced = Prior::new();
    for base in view.base_declared()? {
        view.work().draw(base.services.len() as u64)?;
        for s in &base.services {
            if let Some(code) = s.price.as_ref().and_then(currency) {
                priced.entry(s.name.as_str()).or_default().insert(code);
            }
        }
    }
    super::pairs::answer(view, out, ROW, |model, work, capacity| {
        totals(model, work, capacity, &priced)
    })
}
