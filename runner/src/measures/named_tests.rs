//! Compare completed named tests with requirements fixed before this change.
mod exhaustive;
mod pairs;
mod runtime;
type Counts = std::collections::BTreeMap<&'static str, usize>;
type Comparison = Result<(Counts, Option<Finding>), Reason>;
#[cfg(test)]
mod tests;

use super::{Answers, MeasureId, Unit, UnitName, View, package_records, tool_reports::gap};
use crate::adapters::{EvidenceFact, TestRecord};
use crate::config::declared::{BuildInput, Declared, NamedTest};
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use std::collections::BTreeMap;

const NAME: UnitName = UnitName("named_tests");
const ROWS: &[MeasureId] = &[
    MeasureId("full-small-domain"),
    MeasureId("bounded-exhaustive"),
    pairs::GAP,
    pairs::DATA,
    MeasureId("contract-violations"),
    MeasureId("leaks-at-test-end"),
    MeasureId("every-failure-point"),
    MeasureId("consumer-bad-delivery"),
];
const BAD: Reason = Reason::UnknownForm;

#[derive(Debug)]
pub(super) struct Tests;
pub(super) const UNIT: Tests = Tests;

impl Unit for Tests {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &row in ROWS {
            out.answer_due(&[row], |out| {
                view.remaining(|local| measure(local, out, row))
            });
        }
        Ok(())
    }
}

type TestsAtBases<'a> = BTreeMap<&'a str, Result<&'a NamedTest, Reason>>;

fn required(bases: &[Declared], row: MeasureId) -> Result<TestsAtBases<'_>, Reason> {
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    if bases.len() > 4 {
        return Err(Reason::TooManyBases);
    }
    let mut groups = BTreeMap::new();
    for (index, base) in bases.iter().enumerate() {
        for test in base.named_tests.iter().filter(|t| t.check.row() == row.0) {
            if ![&test.name, &test.producer, &test.version, &test.test]
                .iter()
                .all(|s| BuildInput::valid_step(s))
            {
                return Err(BAD);
            }
            let entry = groups.entry(test.name.as_str()).or_insert((test, 0usize));
            if entry.0 != test || entry.1 != index {
                entry.1 = usize::MAX;
            } else {
                entry.1 += 1;
            }
            if groups.len() > 8192 {
                return Err(Reason::TooLarge);
            }
        }
    }
    if groups.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    Ok(groups
        .into_iter()
        .map(|(key, (test, n))| {
            (
                key,
                if n == bases.len() {
                    Ok(test)
                } else {
                    Err(Reason::UnclearLink)
                },
            )
        })
        .collect())
}

fn eligible(items: &TestsAtBases<'_>) -> Vec<String> {
    items
        .iter()
        .filter(|(_, r)| r.is_ok())
        .map(|(k, _)| (*k).to_owned())
        .collect()
}
pub(crate) fn named_items(bases: &[Declared], row: MeasureId) -> Vec<String> {
    required(bases, row).map_or_else(|_| Vec::new(), |items| eligible(&items))
}

fn decode(name: &str, fact: &EvidenceFact) -> Result<TestRecord, Reason> {
    if fact.path.is_some()
        || fact.line.is_some()
        || fact.tries.is_some()
        || fact.base.is_some()
        || fact.unit.as_deref() != Some("named")
        || fact.value.to_bits() != 1f64.to_bits()
    {
        return Err(BAD);
    }
    let record: TestRecord =
        serde_json::from_str(fact.text.as_deref().ok_or(BAD)?).map_err(|_error| BAD)?;
    if record.name != name || record.observed.row() != fact.row {
        return Err(BAD);
    }
    Ok(record)
}

fn measure(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    out.looked(row, 0);
    let bases = view.base_declared()?;
    view.work()
        .draw(bases.iter().map(|base| base.named_tests.len() as u64).sum())?;
    let tests = required(bases, row)?;
    let changed = runtime::sites(row, view)?;
    let samples = pairs::files(row, view)?;
    let names = eligible(&tests);
    let mut data = if names.is_empty() {
        std::collections::HashMap::new()
    } else {
        package_records::read(
            view.evidence(NAME.0)?,
            row,
            &names,
            Reason::NotReported,
            |_, fact| Ok(fact),
        )?
    };
    for (name, rule) in tests {
        view.work().draw(1)?;
        let result = rule.and_then(|test| {
            let fact = data.remove(name).ok_or(Reason::NotReported)??;
            // Each block pays for parsing and comparing dense result vectors.
            let bytes = fact.text.as_ref().map_or(0, String::len);
            view.work().draw(bytes.div_ceil(64) as u64)?;
            let record = decode(name, fact)?;
            if test.producer != record.producer
                || test.version != record.version
                || test.test != record.test
            {
                return Err(Reason::UnclearLink);
            }
            match row.0 {
                "visible-hidden-gap" => pairs::shares(test, &record.observed, out),
                "unreadable-old-data" => {
                    pairs::decoding(test, &record.observed, bases.len(), view, &samples)
                }
                "full-small-domain" | "bounded-exhaustive" => {
                    exhaustive::compare(test, &record.observed, bases.len())
                }
                _ => runtime::compare(test, &record.observed, bases.len(), &changed),
            }
        });
        match result {
            Err(why) => out.unresolved_item(row, gap(name, why)),
            Ok((counts, finding)) => {
                out.completed_test(row, name, counts);
                out.looked(row, 1);
                if let Some(f) = finding {
                    out.finding(row, f);
                }
            }
        }
    }
    out.weighed(row);
    Ok(())
}

fn issue(test: &NamedTest, text: String, previous: impl Iterator<Item = bool>) -> Finding {
    let mut f = Finding::new(Place::project().named(&test.name), text);
    f.at_base = previous
        .map(|old| {
            if old {
                BaseMatch::There
            } else {
                BaseMatch::NotThere
            }
        })
        .collect();
    f
}
