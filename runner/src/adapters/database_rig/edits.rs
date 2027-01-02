//! Mutation outcomes from tests of changed literal queries.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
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
    identity: String,
    count: usize,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    operator: Operator,
    site: u32,
    outcome: Outcome,
    reached: u32,
    rerun: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Operator {
    Join,
    Null,
    Limit,
    Group,
    Order,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Caught,
    Survived,
    Invalid,
    Equivalent,
    Unreached,
}

impl Snapshot {
    fn inventory(&self) -> Result<BTreeMap<&str, &Query>, Reason> {
        if !self.complete || self.queries.len() != self.count {
            return Err(Reason::ReportCut);
        }
        let mut map = BTreeMap::new();
        for query in &self.queries {
            if query.count != query.edits.len() {
                return Err(Reason::ReportCut);
            }
            if query.line == 0
                || query.path.len() > 4096
                || !records::valid_target(&query.name, &query.path)
                || query.identity.len() != 64
                || !query
                    .identity
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
                || map.insert(query.name.as_str(), query).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(map)
    }
}

impl Query {
    fn fact(&self, item: &str) -> Result<EvidenceFact, Reason> {
        let mut sites = BTreeSet::new();
        let mut counts = [0usize; 5];
        for edit in &self.edits {
            if edit.site == 0 || !sites.insert(edit.site) || edit.reached != self.edits[0].reached {
                return Err(Reason::UnclearLink);
            }
            if edit.reached != edit.rerun
                || (edit.reached == 0) != (edit.outcome == Outcome::Unreached)
            {
                return Err(Reason::ReportCut);
            }
            let at = match edit.outcome {
                Outcome::Caught => 0,
                Outcome::Survived => 1,
                Outcome::Invalid => 2,
                Outcome::Equivalent if edit.operator == Operator::Order => 3,
                Outcome::Equivalent => return Err(Reason::UnknownForm),
                Outcome::Unreached => 4,
            };
            counts[at] += 1;
        }
        Ok(EvidenceFact {
            row: "query-config-mutants".into(),
            item: item.into(),
            path: Some(self.path.clone()),
            line: Some(self.line),
            name: Some(self.name.clone()),
            value: if counts[0] == 0 && counts[1] > 0 {
                1.0
            } else {
                0.0
            },
            base: None,
            unit: None,
            tries: None,
            text: Some(serde_json::to_string(&counts).map_err(|_error| Reason::UnknownForm)?),
        })
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, previous) = super::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    let mut existing = BTreeSet::new();
    for snapshot in &previous {
        for (name, old) in snapshot.inventory()? {
            if !old.edits.is_empty() {
                return Err(Reason::UnclearLink);
            }
            existing.insert((name, old.identity.as_str()));
        }
    }
    let mut facts = Vec::new();
    for (name, query) in head.inventory()? {
        if existing.contains(&(name, query.identity.as_str())) {
            if !query.edits.is_empty() {
                return Err(Reason::UnclearLink);
            }
        } else {
            facts.push(query.fact(item)?);
        }
    }
    Ok(facts)
}

#[cfg(test)]
mod tests;
