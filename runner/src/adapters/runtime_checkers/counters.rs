//! Compare already recorded Go counter test results from a trusted test step.
//! The producer supplies stable function identities, never stack dumps.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    tool: String,
    name: String,
    path: String,
    line: u32,
    language: String,
    tests: Vec<String>,
    functions: Vec<String>,
    changed: Vec<String>,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    complete: bool,
    ran: Vec<String>,
    status: String,
    count: usize,
    pairs: Vec<(String, String)>,
}

fn labels(list: &[String]) -> Result<BTreeSet<&str>, Reason> {
    let mut set = BTreeSet::new();
    if list.is_empty()
        || list
            .iter()
            .any(|id| !records::label(id) || !set.insert(id.as_str()))
    {
        return Err(Reason::UnclearLink);
    }
    Ok(set)
}

impl Run {
    fn results<'a>(
        &'a self,
        revision: &str,
        tests: &BTreeSet<&str>,
        known: &BTreeSet<&str>,
        changed: &BTreeSet<&str>,
    ) -> Result<BTreeSet<(&'a str, &'a str)>, Reason> {
        if self.revision != revision || revision.is_empty() {
            return Err(Reason::OtherTree);
        }
        let status = if self.pairs.is_empty() {
            "passed"
        } else {
            "reported"
        };
        if !self.complete
            || self.status != status
            || self.count != self.pairs.len()
            || &labels(&self.ran)? != tests
        {
            return Err(Reason::ReportCut);
        }
        let mut pairs = BTreeSet::new();
        for (first, second) in &self.pairs {
            let (left, right) = (first.as_str(), second.as_str());
            if !known.contains(left) || !known.contains(right) {
                return Err(Reason::UnclearLink);
            }
            if changed.contains(left) || changed.contains(right) {
                pairs.insert((left.min(right), left.max(right)));
            }
        }
        Ok(pairs)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let report: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let ([base], [old]) = (bases, report.bases.as_slice()) else {
        return Err(Reason::NoBaseReport);
    };
    if report.format != 1
        || report.line == 0
        || report.tool != "go-test-race"
        || report.language != "go"
        || !super::source(&report.path, &report.name, &report.language)
    {
        return Err(Reason::UnknownForm);
    }
    let tests = labels(&report.tests)?;
    let known = labels(&report.functions)?;
    let changed = labels(&report.changed)?;
    if !changed.is_subset(&known) {
        return Err(Reason::UnclearLink);
    }
    let prior = old.results(base, &tests, &known, &changed)?;
    let now = report.head.results(tree, &tests, &known, &changed)?;
    if now
        .len()
        .saturating_mul(report.path.len() + item.len() + 768)
        > 8 << 20
    {
        return Err(Reason::TooLarge);
    }
    Ok(now
        .into_iter()
        .map(|(left, right)| EvidenceFact {
            row: "data-races".into(),
            item: item.into(),
            path: Some(report.path.clone()),
            line: Some(report.line),
            name: Some(format!("{}/{left}+{right}", report.name)),
            value: 1.0,
            base: Some(f64::from(prior.contains(&(left, right)))),
            unit: None,
            tries: None,
            text: Some("The completed Go test reported these two counter accesses together".into()),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_pair_is_counted_once_in_either_order() {
        let data = serde_json::json!({"format":1,"tool":"go-test-race","name":"batch","path":"batch.go","language":"go","line":2,
          "functions":["left","right","other"],"changed":["left"],"tests":["count"],
          "head":{"revision":"new","complete":true,"ran":["count"],"status":"reported","count":3,
            "pairs":[["right","left"],["left","right"],["other","right"]]},
          "bases":[{"revision":"old","complete":true,"ran":["count"],"status":"reported","count":1,"pairs":[["left","right"]]}]});
        let check = |v: &serde_json::Value| read(&v.to_string(), "record", "new", &["old".into()]);
        let facts = check(&data).unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].name.as_deref(), Some("batch/left+right"));
        assert_eq!(facts[0].base, Some(1.0));
        for (field, wrong) in [
            ("/bases/0/complete", false.into()),
            ("/head/count", 1.into()),
            ("/functions/1", "left".into()),
            ("/head/ran/0", "skipped".into()),
            ("/changed/0", "missing".into()),
            ("/head/status", "passed".into()),
        ] {
            let mut bad = data.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(check(&bad).is_err(), "{field}");
        }
    }
}
