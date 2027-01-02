//! Read aggregate counts from a trusted snapshot producer. Never open the data export.
use super::{Adapter, Evidence, EvidenceFact, Request, Room, records};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod calibration;
mod freshness;
mod privacy;
mod samples;
mod skew;
mod slices;
mod split;

/// The name, reference or key, and number of columns identify one feature inventory.
fn inventory<'a, T>(
    current: (&str, &str, usize),
    expected: (&str, &str, usize),
    features: &'a [T],
    labels: impl Fn(&T) -> (&str, &str),
) -> Result<BTreeMap<&'a str, &'a T>, Reason> {
    if current != expected || !records::label(current.0) || !records::label(current.1) {
        return Err(Reason::UnclearLink);
    }
    let mut map = BTreeMap::new();
    for feature in features {
        let (name, unit) = labels(feature);
        if !records::label(name) || !records::label(unit) || map.insert(name, feature).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    Ok(map)
}

pub(super) const ADAPTER: Data = Data;
#[derive(Clone, Copy, Debug)]
pub(super) struct Data;
impl Adapter for Data {
    fn name(&self) -> &'static str {
        "data_rows"
    }
    fn reads_reports(&self) -> bool {
        true
    }
    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(records::collect(
            request,
            records::Layout::Inventory,
            read,
            records::example,
        ))
    }
}

#[derive(Deserialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
enum Check {
    Required,
    Nonempty,
    Minimum(i64),
    Maximum(i64),
    DependsOn(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    name: String,
    column: String,
    check: Check,
    broken: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    dataset: String,
    schema: String,
    complete: bool,
    rows: u32,
    count: usize,
    rules: Vec<Rule>,
}

type Counts = Option<[u32; 2]>;
type Inventory<'a> = BTreeMap<&'a str, &'a Rule>;

impl Snapshot {
    fn missing(&self) -> BTreeMap<&str, u32> {
        self.rules
            .iter()
            .filter(|r| r.check == Check::Required)
            .filter_map(|r| Some((r.column.as_str(), r.broken?)))
            .collect()
    }

    fn inventory(&self) -> Result<Inventory<'_>, Reason> {
        if !self.complete || self.rules.len() != self.count || self.count == 0 {
            return Err(Reason::ReportCut);
        }
        if self.rows == 0 {
            return Err(Reason::Undefined);
        }
        if self.count > 128 || self.rows > 1_000_000 {
            return Err(Reason::TooLarge);
        }
        if !records::label(&self.dataset)
            || self.schema.len() != 64
            || !self.schema.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Reason::UnknownForm);
        }
        let mut identities = BTreeSet::new();
        let mut inventory = BTreeMap::new();
        let absent = self.missing();
        for rule in &self.rules {
            if !records::label(&rule.name)
                || !records::label(&rule.column)
                || inventory.insert(rule.name.as_str(), rule).is_some()
                || !identities.insert((&rule.column, &rule.check))
            {
                return Err(Reason::UnclearLink);
            }
            if let Check::DependsOn(key) = &rule.check {
                if !records::label(key)
                    || key == &rule.column
                    || rule.broken.is_some_and(|n| n >= self.rows)
                {
                    return Err(Reason::UnknownForm);
                }
            } else {
                let n = rule.broken.ok_or(Reason::ReportCut)?;
                // Empty strings and out-of-range values are always present.
                if n > self.rows
                    || (rule.check != Check::Required
                        && absent
                            .get(rule.column.as_str())
                            .is_some_and(|absent| *absent > self.rows - n))
                {
                    return Err(Reason::ReportCut);
                }
            }
        }
        Ok(inventory)
    }

    fn matching(&self, head: &Self, expected: &Inventory<'_>) -> Result<Inventory<'_>, Reason> {
        let previous = self.inventory()?;
        if self.dataset != head.dataset
            || self.schema != head.schema
            || self.count != head.count
            || previous.iter().any(|(name, old)| {
                expected
                    .get(name)
                    .is_none_or(|r| r.column != old.column || r.check != old.check)
            })
        {
            return Err(Reason::UnclearLink);
        }
        Ok(previous)
    }

    fn observations(&self, row: &str, inventory: &Inventory<'_>) -> BTreeMap<String, Counts> {
        let mut data = BTreeMap::new();
        let absent = self.missing();
        let incomplete = |column: &str| absent.get(column).is_some_and(|n| *n > 0);
        let (mut required, mut missing) = (0, 0);
        for rule in inventory.values() {
            let dependency = matches!(rule.check, Check::DependsOn(_));
            if row == "iso-25012-data-quality" {
                if rule.check == Check::Required {
                    required += self.rows;
                    missing += rule.broken.unwrap_or_default();
                }
            } else if dependency == (row == "functional-dependency-g3") {
                let count = if let Check::DependsOn(key) = &rule.check
                    && (incomplete(key) || incomplete(&rule.column))
                {
                    None
                } else {
                    rule.broken
                };
                data.insert(
                    format!("{} / {}", self.dataset, rule.name),
                    count.map(|n| [n, self.rows]),
                );
            }
        }
        if required > 0 {
            data.insert(self.dataset.clone(), Some([required - missing, required]));
        }
        data
    }
}

fn read(
    row: &str,
    path: &Path,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let text = records::experiment_text(path)?;
    if row == "test-data-leakage" {
        return split::read(&text, item, tree, bases);
    }
    if row == "k-anonymity" {
        return privacy::read(&text, item, tree, bases);
    }
    if row == "worst-slice-gap" {
        return slices::read(&text, item, tree, bases);
    }
    if row == "calibration-error" {
        return calibration::read(&text, item, tree, bases);
    }
    if matches!(row, "distribution-distance" | "population-stability-index") {
        return samples::read(row, &text, item, tree, bases);
    }
    if row == "training-serving-skew" {
        return skew::read(&text, item, tree, bases);
    }
    if row == "data-freshness" {
        return freshness::read(&text, item, tree, bases);
    }
    compare(row, &text, item, tree, bases)
}

fn compare(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    let rules = head.inventory()?;
    let current = head.observations(row, &rules);
    if current.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let history = old
        .iter()
        .map(|base| Ok(base.observations(row, &base.matching(&head, &rules)?)))
        .collect::<Result<Vec<_>, Reason>>()?;
    let mut facts = Vec::new();
    for (name, now) in current {
        let mut counts = vec![now];
        for before in &history {
            counts.push(*before.get(&name).ok_or(Reason::NoBaseReport)?);
        }
        let column = name
            .split_once(" / ")
            .and_then(|(_, key)| rules.get(key))
            .map(|r| r.column.as_str());
        let payload =
            serde_json::to_string(&(column, &counts)).map_err(|_error| Reason::UnknownForm)?;
        let value = |[part, total]: [u32; 2]| {
            if row == "broken-data-rules" {
                f64::from(part)
            } else {
                f64::from(part) / f64::from(total)
            }
        };
        facts.push(EvidenceFact {
            row: row.into(),
            item: item.into(),
            name: Some(name),
            text: Some(payload),
            path: None,
            line: None,
            unit: None,
            value: now.map_or(0.0, value),
            base: match counts.as_slice() {
                [_, previous] => previous.map(value),
                _ => None,
            },
            tries: None,
        });
    }
    Ok(facts)
}
