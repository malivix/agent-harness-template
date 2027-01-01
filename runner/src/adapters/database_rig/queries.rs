//! Inventory of prepared queries after applying each revision's migrations.
use super::{EvidenceFact, Reason, records};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    version: String,
    complete: bool,
    head: Snapshot,
    bases: Vec<Snapshot>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    migrated: bool,
    complete: bool,
    count: usize,
    queries: Vec<Query>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    name: String,
    path: String,
    line: u32,
    result: Preparation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preparation {
    Fits,
    Invalid,
    WrongType,
    Unknown,
}

impl Snapshot {
    fn inventory(&self) -> Result<BTreeMap<&str, Preparation>, Reason> {
        if !self.complete || self.count != self.queries.len() {
            return Err(Reason::ReportCut);
        }
        if !self.migrated {
            return Err(Reason::ToolFailed);
        }
        let mut results = BTreeMap::new();
        for q in &self.queries {
            if q.line == 0
                || q.path.len() > 4096
                || !records::valid_target(&q.name, &q.path)
                || results.insert(q.name.as_str(), q.result).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(results)
    }
}

/// Keep each base's observation in request order. An absent query and a
/// query whose preparation was inconclusive are different observations.
pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if report.format != 1
        || !records::label(&report.producer)
        || report.version.trim().is_empty()
        || report.version.len() > 128
        || report.version.chars().any(char::is_control)
    {
        return Err(Reason::UnknownForm);
    }
    if !report.complete {
        return Err(Reason::ReportCut);
    }
    if tree.is_empty() || report.head.revision != tree {
        return Err(Reason::OtherTree);
    }
    if bases.is_empty() || bases.len() != report.bases.len() {
        return Err(Reason::NoBaseReport);
    }
    if bases.len() > 4 {
        return Err(Reason::TooManyBases);
    }
    report.head.inventory()?;
    let mut previous = BTreeMap::new();
    for snapshot in &report.bases {
        if snapshot.revision.is_empty()
            || previous
                .insert(&snapshot.revision, snapshot.inventory()?)
                .is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    let history = bases
        .iter()
        .map(|base| previous.remove(base).ok_or(Reason::OtherTree))
        .collect::<Result<Vec<_>, _>>()?;
    let mut facts = Vec::with_capacity(report.head.count);
    for query in report.head.queries {
        let prior: Vec<_> = history
            .iter()
            .map(|map| map.get(query.name.as_str()).copied())
            .collect();
        let observed =
            serde_json::to_string(&(query.result, &prior)).map_err(|_error| Reason::UnknownForm)?;
        facts.push(EvidenceFact {
            row: "queries-off-schema".into(),
            item: item.into(),
            path: Some(query.path),
            line: Some(query.line),
            name: Some(query.name),
            value: if matches!(query.result, Preparation::Invalid | Preparation::WrongType) {
                1.0
            } else {
                0.0
            },
            base: match prior.as_slice() {
                [Some(Preparation::Invalid | Preparation::WrongType)] => Some(1.0),
                [None | Some(Preparation::Fits)] => Some(0.0),
                _ => None,
            },
            unit: None,
            tries: None,
            text: Some(observed),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
