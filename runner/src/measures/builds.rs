//! Compare shipped files and compiler results for matching targets and settings.
use super::tool_reports::{gap, whole_number};
use super::{Answers, MeasureId, Unit, UnitName, View, package_records};
use crate::adapters::EvidenceFact;
use crate::config::declared::Declared;
use crate::engine::answer::{BaseValue, Place, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

pub(super) const UNIT: Builds = Builds;
const NAME: UnitName = UnitName("builds");
const SCRIPT: MeasureId = MeasureId("script-size");
const REPEAT: MeasureId = MeasureId("reproducible-build");
const SIZE: MeasureId = MeasureId("shipped-size");
#[derive(Debug)]
pub(super) struct Builds;
impl Unit for Builds {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            SIZE | SCRIPT
                | REPEAT
                | drift::ROW
                | plans::ROW
                | inputs::SETUP
                | inputs::ROW
                | targets::ROW
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[targets::ROW], |out| targets::measure(view, out));
        for row in [SIZE, SCRIPT, REPEAT] {
            out.answer_due(&[row], |out| measure(row, view, out));
        }
        for row in [inputs::ROW, inputs::SETUP, plans::ROW, drift::ROW] {
            out.answer_due(&[row], |out| inputs::measure(row, view, out));
        }
        Ok(())
    }
}

fn records<'a, K: AsRef<str>, V, T>(
    view: &'a View<'_>,
    row: MeasureId,
    limits: &BTreeMap<K, Result<V, Reason>>,
    parse: impl FnMut(&'a str, &'a EvidenceFact) -> Result<T, Reason>,
) -> Result<std::collections::HashMap<&'a str, Result<T, Reason>>, Reason> {
    let items: Vec<_> = limits
        .iter()
        .filter(|(_, rule)| rule.is_ok())
        .map(|(key, _)| key.as_ref().to_owned())
        .collect();
    if items.is_empty() {
        return Ok(std::collections::HashMap::new());
    }
    package_records::read(
        view.evidence(NAME.0)?,
        row,
        &items,
        Reason::NotReported,
        parse,
    )
}

fn check_unit(fact: &EvidenceFact, unit: &str) -> Result<(), Reason> {
    if fact.path.is_some()
        || fact.line.is_some()
        || fact.tries.is_some()
        || fact.unit.as_deref() != Some(unit)
    {
        return Err(Reason::UnknownForm);
    }
    Ok(())
}

fn measure(row: MeasureId, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    out.looked(row, 0);
    let bases = view.base_declared()?;
    let limits = budgets(bases, row)?;
    view.work().draw(
        bases
            .iter()
            .map(|base| {
                if row == REPEAT {
                    base.reproducible.len() as u64
                } else {
                    base.limits.len() as u64
                }
            })
            .sum(),
    )?;
    let data = records(view, row, &limits, |_, fact| {
        numbers(fact, bases.len(), row)
    })?;
    for (index, (name, limit)) in limits.into_iter().enumerate() {
        view.work().draw(1)?;
        let limit = match limit {
            Ok(valid) => valid,
            Err(why) => {
                let missing = if valid_name(name, row) {
                    gap(name, why)
                } else {
                    gap(&format!("invalid output {}", index + 1), why)
                };
                out.unresolved_item(row, missing);
                continue;
            }
        };
        let record = data.get(name).ok_or(Reason::NotReported)?;
        let (now, prior) = match record {
            Err(why) => {
                out.unresolved_item(row, gap(name, *why));
                continue;
            }
            Ok(pair) => pair,
        };
        let place = Place::project().named(name);
        describe(row, &place, (*now, prior), limit, out);
        out.looked(row, 1);
        let values = prior
            .iter()
            .map(|b| BaseValue::same(Value::count(*b)))
            .collect();
        out.value(
            row,
            place,
            Sides {
                head: Value::count(*now),
                bases: values,
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}

fn describe(
    row: MeasureId,
    place: &Place,
    (now, prior): (u64, &[u64]),
    limit: u64,
    out: &mut Answers<'_>,
) {
    if row == REPEAT {
        let state = |n: u64| if n == 1 { "identical" } else { "different" };
        let before = prior
            .iter()
            .map(|n| state(*n))
            .collect::<Vec<_>>()
            .join(", ");
        out.explain(
            row,
            place,
            format!("two builds were {}, previous results {before}", state(now)),
        );
        return;
    }
    let before = prior
        .iter()
        .map(|prev| format!("{prev} ({:+})", i128::from(now) - i128::from(*prev)))
        .collect::<Vec<_>>()
        .join(", ");
    let (label, within) = if row == SCRIPT {
        (
            "allowed growth",
            prior.iter().any(|b| now.saturating_sub(*b) <= limit),
        )
    } else {
        ("budget", now <= limit)
    };
    let text = format!("{now} bytes, {label} {limit} bytes, previous sizes and changes {before}");
    out.explain(row, place, text);
    if within {
        out.informational(row, place);
    }
}
type Budgets<'a> = BTreeMap<&'a str, Result<u64, Reason>>;

fn one(base: &Declared, row: MeasureId) -> Budgets<'_> {
    let mut limits = BTreeMap::new();
    if row == REPEAT {
        for name in &base.reproducible {
            let valid = valid_name(name, row)
                .then_some(1)
                .ok_or(Reason::UnknownForm);
            limits
                .entry(name.as_str())
                .and_modify(|v| *v = Err(Reason::UnknownForm))
                .or_insert(valid);
        }
        return limits;
    }
    for limit in base.limits.iter().filter(|l| l.row == row.0) {
        let amount = whole_number(limit.value)
            .filter(|_| limit.unit == "bytes" && valid_name(&limit.place, row))
            .ok_or(Reason::UnknownForm);
        limits
            .entry(limit.place.as_str())
            .and_modify(|v| *v = Err(Reason::UnknownForm))
            .or_insert(amount);
    }
    limits
}

fn valid_name(name: &str, row: MeasureId) -> bool {
    let name = if row == SCRIPT {
        let Some((entry, "raw" | "gzip")) = name.rsplit_once('#') else {
            return false;
        };
        entry
    } else {
        if !name.contains('/') {
            return false;
        }
        name
    };
    name.len() <= 512
        && name.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        })
}

pub(crate) fn budgets(bases: &[Declared], row: MeasureId) -> Result<Budgets<'_>, Reason> {
    let (first, others) = bases.split_first().ok_or(Reason::NoMergeBase)?;
    let mut limits = one(first, row);
    for base in others {
        let policy = one(base, row);
        for &name in policy.keys() {
            limits.entry(name).or_insert(Err(Reason::UnclearLink));
        }
        for (name, amount) in &mut limits {
            if policy.get(name) != Some(amount) {
                *amount = Err(Reason::UnclearLink);
            }
        }
    }
    if limits.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(limits)
}

fn numbers(fact: &EvidenceFact, bases: usize, row: MeasureId) -> Result<(u64, Vec<u64>), Reason> {
    let bad = Reason::UnknownForm;
    check_unit(fact, if row == REPEAT { "identical" } else { "bytes" })?;
    let valid = |n: &u64| if row == REPEAT { *n <= 1 } else { *n > 0 };
    let scalar = |n| whole_number(n).filter(valid).ok_or(bad);
    // The common adapter protocol clears a scalar base whenever a change
    // has multiple bases. Such comparisons carry a single ordered list.
    let mut previous = Vec::new();
    if let Some(extra) = &fact.text {
        if bases <= 1 || fact.base.is_some() || extra.len() > 67 {
            return Err(bad);
        }
        for n in extra.split(' ') {
            let value = n.parse::<u64>().map_err(|_error| bad)?;
            if !valid(&value) || value >= 9_000_000_000_000_000 || value.to_string() != n {
                return Err(bad);
            }
            previous.push(value);
        }
    } else {
        previous.push(scalar(fact.base.ok_or(Reason::NoBaseReport)?)?);
    }
    if previous.len() != bases {
        return Err(Reason::NoBaseReport);
    }
    Ok((scalar(fact.value)?, previous))
}

mod drift;
mod inputs;
mod plans;
pub(crate) use inputs::input_items;
mod targets;
#[cfg(test)]
mod tests;
pub(crate) use targets::target_items;
#[cfg(test)]
mod drift_tests;
#[cfg(test)]
mod inputs_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod setup_tests;
