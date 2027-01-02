//! Recorded exchanges in a disposable in-process test. Keep only the public
//! operation template, case label and mismatch class in the evidence.
use super::{EvidenceFact, Reason, records};
use crate::engine::{Work, facts::FactSet};
use crate::formats::{
    ContractOperation,
    response::{self, Document},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod classify;
mod shape;
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    revision: String,
    spec: String,
    document: String,
    prefix: String,
    seed: u64,
    ready: bool,
    complete: bool,
    count: usize,
    requests: Vec<Exchange>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    case: String,
    method: String,
    path: String,
    valid: bool,
    status: i32,
    generated: Option<bool>,
    headers: Vec<(String, String)>,
    body: Vec<serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ReplyObservation {
    pub(crate) documents: Vec<String>,
    pub(crate) incomplete: bool,
    pub(crate) total: usize,
    pub(crate) tried: usize,
    pub(crate) issues: Vec<Issue>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Issue {
    pub(crate) line: u32,
    pub(crate) name: String,
    pub(crate) reason: String,
    pub(crate) prior: Vec<Option<bool>>,
}

struct Trial<'a> {
    operations: BTreeMap<&'a str, &'a ContractOperation>,
    calls: BTreeSet<&'a str>,
    cases: BTreeMap<&'a str, (&'a str, BTreeSet<&'static str>)>,
    shapes: BTreeMap<&'a str, String>,
    unresolved: BTreeSet<&'a str>,
}

fn trial<'a>(
    row: &str,
    run: &'a Snapshot,
    doc: &'a Document,
    work: &Work,
) -> Result<Trial<'a>, Reason> {
    let mut trial = Trial {
        operations: BTreeMap::new(),
        calls: BTreeSet::new(),
        cases: BTreeMap::new(),
        shapes: BTreeMap::new(),
        unresolved: BTreeSet::new(),
    };
    for op in &doc.spec.operations {
        if op.name.len() > 512
            || op.name.chars().any(char::is_control)
            || !op
                .name
                .split_once(' ')
                .is_some_and(|(_, path)| path.starts_with('/'))
            || op.outputs.is_empty()
            || trial.operations.insert(&op.name, op).is_some()
        {
            return Err(Reason::UnknownForm);
        }
        if row == "operation-coverage" {
            trial.shapes.insert(&op.name, shape::digest(doc, op, work)?);
        }
    }
    let mut cases = BTreeSet::new();
    for request in &run.requests {
        if !records::label(&request.case) || request.body.len() > 1 || !cases.insert(&request.case)
        {
            return Err(Reason::UnknownForm);
        }
        if row == "operation-coverage" && request.generated == Some(true) {
            continue;
        }
        let matches = classify::candidates(doc, request, &run.prefix, work)?;
        let &[op] = matches.as_slice() else {
            // An unmatched call still leaves a gap. Only matching templates
            // could have received a call with multiple possible destinations.
            trial.unresolved.insert("");
            trial
                .unresolved
                .extend(matches.iter().map(|op| op.name.as_str()));
            continue;
        };
        work.draw((op.name.len() + 1) as u64)?;
        if row == "operation-coverage" {
            if request.generated == Some(false) {
                trial.calls.insert(&op.name);
            } else {
                trial.unresolved.insert(&op.name);
            }
            continue;
        }
        let problems = if row == "answers-off-contract" {
            match classify::contract(doc, op, request, work) {
                Ok(found) => found,
                Err(Reason::UnknownForm) => {
                    trial.unresolved.insert(&op.name);
                    continue;
                }
                Err(reason) => return Err(reason),
            }
        } else {
            classify::status(request)
        };
        trial.cases.insert(&request.case, (&op.name, problems));
    }
    if row == "operation-coverage" && trial.calls.is_empty() {
        return Err(Reason::NoSamples);
    }
    Ok(trial)
}

impl Trial<'_> {
    fn previous(&self, name: &str, case: &str, problem: &str) -> Option<bool> {
        if !self.operations.contains_key(name) {
            return Some(false);
        }
        let (operation, issues) = self.cases.get(case)?;
        (*operation == name).then(|| issues.contains(problem))
    }

    fn compare(&self, row: &str, history: &[Self], out: &mut ReplyObservation) {
        if row == "operation-coverage" {
            for (&name, op) in &self.operations {
                if history
                    .iter()
                    .any(|old| old.shapes.get(name) == self.shapes.get(name))
                {
                    continue;
                }
                out.total += 1;
                if self.calls.contains(name) {
                    out.tried += 1;
                    continue;
                }
                if self.unresolved.contains(name) {
                    continue;
                }
                out.issues.push(Issue {
                    line: op.line,
                    name: name.into(),
                    reason: "No recorded test called this changed operation.".into(),
                    prior: vec![Some(false); history.len()],
                });
            }
            return;
        }
        out.total = self.operations.len();
        out.tried = self.cases.len();
        for (&case, (name, problems)) in &self.cases {
            for &problem in problems {
                let prior = history
                    .iter()
                    .map(|old| old.previous(name, case, problem))
                    .collect();
                out.issues.push(Issue {
                    line: self.operations[name].line,
                    name: format!("{name} {case} {problem}"),
                    reason: classify::explain(problem).into(),
                    prior,
                });
            }
        }
    }
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (now, history) = records::snapshots::<Snapshot>(text, tree, bases, |s| &s.revision)?;
    let work = Work::new(8_000_000, None, FactSet::default());
    let mut data = ReplyObservation {
        documents: Vec::new(),
        incomplete: false,
        total: 0,
        tried: 0,
        issues: Vec::new(),
    };
    let runs = std::iter::once(&now).chain(&history);
    let mut documents = Vec::new();
    for run in runs.clone() {
        if !run.ready || !run.complete || run.count != run.requests.len() {
            return Err(Reason::ReportCut);
        }
        if run.count == 0 {
            return Err(Reason::NoSamples);
        }
        if run.seed != now.seed
            || run.prefix != now.prefix
            || run.spec != now.spec
            || run.spec.len() > 4096
            || !records::valid_target("spec", &run.spec)
            || !(run.prefix.is_empty() || run.prefix.starts_with('/') && !run.prefix.ends_with('/'))
        {
            return Err(Reason::UnclearLink);
        }
        documents.push(response::document(&run.spec, &run.document, &work)?);
        data.documents
            .push(crate::sha256::hex(run.document.as_bytes()));
    }
    let trials = runs
        .zip(&documents)
        .map(|(run, doc)| trial(row, run, doc, &work))
        .collect::<Result<Vec<_>, _>>()?;
    let (current, earlier) = trials.split_first().ok_or(Reason::NoSamples)?;
    if row != "operation-coverage" && current.cases.is_empty() {
        return Err(Reason::UnknownForm);
    }
    data.incomplete = !current.unresolved.is_empty();
    current.compare(row, earlier, &mut data);
    let value = f64::from(u32::try_from(data.issues.len()).map_err(|_error| Reason::TooLarge)?);
    let prior = data
        .issues
        .iter()
        .filter(|issue| issue.prior == [Some(true)])
        .count();
    let base = f64::from(u32::try_from(prior).map_err(|_error| Reason::TooLarge)?);
    Ok(vec![EvidenceFact {
        row: row.into(),
        item: item.into(),
        path: Some(now.spec),
        name: None,
        line: None,
        unit: None,
        tries: None,
        value,
        base: (bases.len() == 1).then_some(base),
        text: Some(serde_json::to_string(&data).map_err(|_error| Reason::UnknownForm)?),
    }])
}
