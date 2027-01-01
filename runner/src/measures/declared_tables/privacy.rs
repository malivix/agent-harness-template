//! Sequential composition over the full history of each declared population.
use crate::config::declared::{PrivacyLedger, PrivacyRelease};
use crate::engine::{
    Work,
    answer::{Amount, Place, Reason, Rests, Sides, Value},
};
use crate::measures::{Answers, Crossing, MeasureId, View};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("privacy-loss");

// Use a common scale for all checks and additions. A binary float is used
// only after the comparison, for the numeric display shared by all rows.
const SCALE: u128 = 1_000_000_000_000_000_000;
fn decimal(text: &str) -> Result<u128, Reason> {
    let (whole, tail) = match text.split_once('.') {
        Some((_, "")) => return Err(Reason::UnknownForm),
        Some(parts) => parts,
        None => (text, ""),
    };
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(tail.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(Reason::UnknownForm);
    }
    let fraction = tail.trim_end_matches('0');
    if fraction.len() > 18 {
        return Err(Reason::TooLarge);
    }
    let whole = whole.parse::<u128>().map_err(|_size| Reason::TooLarge)?;
    let mut part = 0u128;
    for digit in fraction.bytes() {
        part = part * 10 + u128::from(digit - b'0');
    }
    for _ in fraction.len()..18 {
        part *= 10;
    }
    whole
        .checked_mul(SCALE)
        .and_then(|n| n.checked_add(part))
        .ok_or(Reason::TooLarge)
}
fn display(n: u128) -> String {
    let text = format!("{}.{:018}", n / SCALE, n % SCALE);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct Pair {
    epsilon: u128,
    delta: u128,
}
impl Pair {
    fn read(epsilon: &str, delta: &str, work: &Work) -> Result<Self, Reason> {
        work.draw(1 + epsilon.len() as u64 + delta.len() as u64)?;
        let epsilon = decimal(epsilon)?;
        let delta = decimal(delta)?;
        if delta >= SCALE {
            return Err(Reason::UnknownForm);
        }
        Ok(Self { epsilon, delta })
    }
    fn add(&mut self, cost: Self) -> Result<(), Reason> {
        self.epsilon = self
            .epsilon
            .checked_add(cost.epsilon)
            .ok_or(Reason::TooLarge)?;
        self.delta = self.delta.checked_add(cost.delta).ok_or(Reason::TooLarge)?;
        Ok(())
    }
}

struct History<'a> {
    limit: Pair,
    total: Pair,
    charges: Vec<(&'a str, Pair)>,
}
type Index<'a> = BTreeMap<&'a str, History<'a>>;

fn history<'a>(ledger: &'a PrivacyLedger, work: &Work) -> Result<History<'a>, Reason> {
    if ledger.version != 1
        || ledger.accounting != "additive"
        || ledger.source.trim().is_empty()
        || ledger.name.trim().is_empty()
        || ledger.name.contains(['\n', '\r'])
        || ledger.releases.len() != ledger.release_count as usize
    {
        return Err(Reason::UnknownForm);
    }
    let limit = Pair::read(&ledger.epsilon_budget, &ledger.delta_budget, work)?;
    let mut total = Pair::default();
    let mut ids = BTreeSet::new();
    let mut charges = Vec::new();
    for (
        expected,
        PrivacyRelease {
            number,
            id,
            epsilon,
            delta,
        },
    ) in (1u64..).zip(&ledger.releases)
    {
        work.draw(1 + id.len() as u64)?;
        if u64::from(*number) != expected || id.trim().is_empty() || !ids.insert(id) {
            return Err(Reason::UnknownForm);
        }
        let cost = Pair::read(epsilon, delta, work)?;
        total.add(cost)?;
        charges.push((id.as_str(), cost));
    }
    Ok(History {
        limit,
        total,
        charges,
    })
}

fn index<'a>(ledgers: &'a [PrivacyLedger], work: &Work) -> Result<Index<'a>, Reason> {
    let mut result = Index::new();
    for ledger in ledgers {
        work.draw(1 + ledger.name.len() as u64 + ledger.source.len() as u64)?;
        if result
            .insert(&ledger.name, history(ledger, work)?)
            .is_some()
        {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(result)
}

fn report(name: &str, entry: &History<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    for (unit, spent, limit) in [
        ("epsilon", entry.total.epsilon, entry.limit.epsilon),
        ("delta", entry.total.delta, entry.limit.delta),
    ] {
        let place = Place::project().named(&format!("{name} {unit}"));
        let crossing = if spent > limit {
            Crossing::Beyond
        } else {
            Crossing::Within
        };
        let shown = display(spent);
        let number = shown.parse::<f64>().map_err(|_number| Reason::TooLarge)?;
        let note = format!(
            "Across {} recorded releases, {name} uses {shown} {unit} against a budget of {}.",
            entry.charges.len(),
            display(limit)
        );
        out.explain(ROW, &place, note);
        out.declared_result(ROW, &place, crossing);
        out.value(
            ROW,
            place,
            Sides::head(Value::exact(Amount::Number(number))),
            Rests::OnScope,
        );
    }
    Ok(())
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut current = index(&view.declared()?.privacy_ledgers, view.work())?;
    let bases = view.base_declared()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    for base in bases {
        for (name, old) in index(&base.privacy_ledgers, view.work())? {
            let now = current.get_mut(name).ok_or(Reason::PartUnread)?;
            if !now.charges.starts_with(&old.charges) {
                return Err(Reason::UnknownForm);
            }
            now.limit.epsilon = old.limit.epsilon.min(now.limit.epsilon);
            now.limit.delta = old.limit.delta.min(now.limit.delta);
        }
    }
    if current.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    out.looked(ROW, current.len() as u64);
    for (name, entry) in current {
        report(name, &entry, out)?;
    }
    Ok(())
}
