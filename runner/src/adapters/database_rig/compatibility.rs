//! Old callers on populated databases, one upgrade per merge base.
use super::{EvidenceFact, Preparation, Reason, records};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    version: String,
    head: String,
    complete: bool,
    trials: Vec<Trial>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trial {
    revision: String,
    complete: bool,
    migrated: bool,
    seeded_rows: u64,
    migrated_rows: u64,
    count: usize,
    queries: Vec<Pair>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    name: String,
    path: String,
    line: u32,
    before: Preparation,
    after: Preparation,
}

impl Pair {
    fn fact(&self, item: &str, base: Option<&str>) -> EvidenceFact {
        let name = base.map_or_else(
            || self.name.clone(),
            |rev| format!("{} at {rev}", self.name),
        );
        let (value, unit, text) = match (self.before, self.after) {
            (Preparation::Fits, Preparation::Fits) => (0.0, None, None),
            (Preparation::Fits, Preparation::Invalid) => (
                1.0,
                None,
                Some("the old query no longer resolves after migration".into()),
            ),
            (Preparation::Fits, Preparation::WrongType) => (
                1.0,
                None,
                Some("the old query now returns different column types".into()),
            ),
            (Preparation::Fits, Preparation::WrongArity) => (
                1.0,
                None,
                Some("the old insert supplies the wrong number of values".into()),
            ),
            _ => (0.0, Some("unresolved".into()), None),
        };
        EvidenceFact {
            row: "old-release-new-schema".into(),
            item: item.into(),
            name: Some(name),
            path: Some(self.path.clone()),
            line: Some(self.line),
            value,
            base: Some(0.0),
            unit,
            text,
            tries: None,
        }
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if !report.complete {
        return Err(Reason::ReportCut);
    }
    super::validate(
        report.format,
        &report.producer,
        &report.version,
        &report.head,
        tree,
    )?;
    super::check_bases(report.trials.len(), bases)?;
    let mut trials = BTreeMap::new();
    for trial in &report.trials {
        if trial.revision.is_empty() || trials.insert(&trial.revision, trial).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    let mut facts = Vec::new();
    for base in bases {
        let trial = trials.remove(base).ok_or(Reason::OtherTree)?;
        if !trial.complete || trial.count == 0 || trial.queries.len() != trial.count {
            return Err(Reason::ReportCut);
        }
        if !trial.migrated || trial.seeded_rows == 0 || trial.migrated_rows == 0 {
            return Err(Reason::ToolFailed);
        }
        let mut names = BTreeSet::new();
        for pair in &trial.queries {
            if pair.line == 0
                || pair.path.len() > 4096
                || !records::valid_target(&pair.name, &pair.path)
                || !names.insert(&pair.name)
            {
                return Err(Reason::UnclearLink);
            }
            facts.push(pair.fact(item, (bases.len() > 1).then_some(base.as_str())));
        }
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
