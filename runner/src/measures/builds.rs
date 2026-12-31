//! Sizes of final artifacts for the same target, toolchain and settings.
use super::tool_reports::{gap, whole_number};
use super::{Answers, MeasureId, Unit, UnitName, View, package_records};
use crate::adapters::EvidenceFact;
use crate::config::declared::Declared;
use crate::engine::answer::{BaseValue, Place, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

pub(super) const UNIT: Builds = Builds;
const NAME: UnitName = UnitName("builds");
const SIZE: MeasureId = MeasureId("shipped-size");
#[derive(Debug)]
pub(super) struct Builds;
impl Unit for Builds {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == SIZE
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.looked(SIZE, 0);
        let bases = view.base_declared()?;
        let limits = budgets(bases)?;
        view.work()
            .draw(bases.iter().map(|base| base.limits.len() as u64).sum())?;
        let items: Vec<_> = limits.keys().map(|p| (*p).to_owned()).collect();
        let data = package_records::read(
            view.evidence(NAME.0)?,
            SIZE,
            &items,
            Reason::NotReported,
            |_, fact| sizes(fact, bases.len()),
        )?;
        for (name, limit) in limits {
            view.work().draw(1)?;
            let record = data.get(name).ok_or(Reason::NotReported)?;
            let (now, prior) = match record {
                Err(why) => {
                    out.unresolved_item(SIZE, gap(name, *why));
                    continue;
                }
                Ok(pair) => pair,
            };
            let place = Place::project().named(name);
            let before = prior
                .iter()
                .map(|prev| format!("{prev} ({:+})", i128::from(*now) - i128::from(*prev)))
                .collect::<Vec<_>>()
                .join(", ");
            let text =
                format!("{now} bytes, budget {limit} bytes, previous sizes and changes {before}");
            out.explain(SIZE, &place, text);
            if *now <= limit {
                out.informational(SIZE, &place);
            }
            out.looked(SIZE, 1);
            let values = prior
                .iter()
                .map(|b| BaseValue::same(Value::count(*b)))
                .collect();
            out.value(
                SIZE,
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
}

fn one(base: &Declared) -> Result<BTreeMap<&str, u64>, Reason> {
    let mut limits = BTreeMap::new();
    for limit in base.limits.iter().filter(|l| l.row == SIZE.0) {
        let size = whole_number(limit.value).ok_or(Reason::UnknownForm)?;
        if limit.unit != "bytes"
            || !valid_name(&limit.place)
            || limits.insert(limit.place.as_str(), size).is_some()
        {
            return Err(Reason::UnknownForm);
        }
    }
    if limits.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(limits)
}

fn valid_name(name: &str) -> bool {
    name.len() <= 512
        && name.contains('/')
        && name.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        })
}

pub(crate) fn budgets(bases: &[Declared]) -> Result<BTreeMap<&str, u64>, Reason> {
    let (first, others) = bases.split_first().ok_or(Reason::NoMergeBase)?;
    let limits = one(first)?;
    for base in others {
        if one(base)? != limits {
            return Err(Reason::UnclearLink);
        }
    }
    Ok(limits)
}

fn sizes(fact: &EvidenceFact, bases: usize) -> Result<(u64, Vec<u64>), Reason> {
    let bad = Reason::UnknownForm;
    if fact.path.is_some()
        || fact.line.is_some()
        || fact.tries.is_some()
        || fact.unit.as_deref() != Some("bytes")
    {
        return Err(bad);
    }
    let bytes = |n| whole_number(n).filter(|n| *n > 0).ok_or(bad);
    // The common adapter protocol clears a scalar base whenever a change
    // has multiple bases. Such comparisons carry a single ordered list.
    let mut previous = Vec::new();
    if let Some(extra) = &fact.text {
        if bases <= 1 || fact.base.is_some() || extra.len() > 67 {
            return Err(bad);
        }
        for n in extra.split(' ') {
            let value = n.parse::<u64>().map_err(|_error| bad)?;
            if value == 0 || value >= 9_000_000_000_000_000 || value.to_string() != n {
                return Err(bad);
            }
            previous.push(value);
        }
    } else {
        previous.push(bytes(fact.base.ok_or(Reason::NoBaseReport)?)?);
    }
    if previous.len() != bases {
        return Err(Reason::NoBaseReport);
    }
    Ok((bytes(fact.value)?, previous))
}

#[cfg(test)]
mod tests;
