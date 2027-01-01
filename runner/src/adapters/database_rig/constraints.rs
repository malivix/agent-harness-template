//! A named database constraint needs both a valid row and an invalid row.
//! A different constraint can reject the latter before the target sees it.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    version: String,
    path: String,
    head: Schema,
    bases: Vec<Schema>,
    complete: bool,
    tests: Vec<Pair>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Schema {
    revision: String,
    complete: bool,
    count: usize,
    rules: Vec<String>,
}

impl Schema {
    fn names(&self) -> Result<BTreeSet<&str>, Reason> {
        if !self.complete || self.rules.len() != self.count {
            return Err(Reason::ReportCut);
        }
        let mut names = BTreeSet::new();
        for name in &self.rules {
            if !records::label(name) || !names.insert(name.as_str()) {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(names)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    rule: String,
    line: u32,
    valid: Outcome,
    invalid: Outcome,
    rolled_back: [bool; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Accepted,
    Refused(String),
    Unknown,
}

impl Pair {
    fn fact(&self, item: &str, path: &str, head: &BTreeSet<&str>) -> Result<EvidenceFact, Reason> {
        if self.rolled_back != [true, true] || self.line == 0 {
            return Err(Reason::ReportCut);
        }
        for attempt in [&self.valid, &self.invalid] {
            if let Outcome::Refused(rule) = attempt
                && !head.contains(rule.as_str())
            {
                return Err(Reason::UnclearLink);
            }
        }
        let (value, unit) = match (&self.valid, &self.invalid) {
            (Outcome::Accepted, Outcome::Accepted) => (1.0, None),
            (Outcome::Accepted, Outcome::Refused(rule)) if rule == &self.rule => (0.0, None),
            _ => (0.0, Some("unresolved".into())),
        };
        Ok(EvidenceFact {
            row: "constraint-coverage".into(),
            item: item.into(),
            path: Some(path.into()),
            line: Some(self.line),
            name: Some(self.rule.clone()),
            value,
            base: Some(0.0),
            unit,
            tries: None,
            text: (value > 0.0).then(|| "the new constraint accepted the invalid example".into()),
        })
    }
}

/// A rule counts as new only when every expected base lacks it.
pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if report.format != 1
        || !records::valid_target(&report.producer, &report.path)
        || report.path.len() > 4096
        || report.version.trim().is_empty()
        || report.version.len() > 128
        || report.version.chars().any(char::is_control)
    {
        return Err(Reason::UnknownForm);
    }
    if tree.is_empty() || report.head.revision != tree {
        return Err(Reason::OtherTree);
    }
    if !report.complete {
        return Err(Reason::ReportCut);
    }
    let head = report.head.names()?;
    let mut pending = head.clone();
    let mut expected: BTreeSet<_> = bases.iter().map(String::as_str).collect();
    if expected.is_empty()
        || expected.contains("")
        || expected.len() != bases.len()
        || report.bases.len() != bases.len()
    {
        return Err(Reason::NoBaseReport);
    }
    for old in &report.bases {
        if !expected.remove(old.revision.as_str()) {
            return Err(Reason::OtherTree);
        }
        for name in old.names()? {
            pending.remove(name);
        }
    }
    let mut facts = Vec::new();
    for pair in &report.tests {
        if !pending.remove(pair.rule.as_str()) {
            return Err(Reason::UnclearLink);
        }
        facts.push(pair.fact(item, &report.path, &head)?);
    }
    if !pending.is_empty() {
        return Err(Reason::ReportCut);
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
