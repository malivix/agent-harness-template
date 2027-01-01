//! Functional mutation reports. One completed replay is enough to show
//! that a property noticed a change. Every eligible edit must be accounted for.
use super::functional::Run;
use super::{EvidenceFact, Reason};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    path: String,
    revision: String,
    tool: String,
    version: String,
    settings: String,
    complete: bool,
    baseline: Vec<Check>,
    statements: Vec<Statement>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    name: String,
    run: Run,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Statement {
    line: u32,
    planned: Vec<String>,
    edits: Vec<Edit>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    id: String,
    state: String,
    results: Vec<Check>,
}

impl Report {
    fn properties(&self) -> Result<BTreeMap<&str, u32>, Reason> {
        if self.baseline.is_empty() || self.statements.is_empty() || !self.complete {
            return Err(Reason::ReportCut);
        }
        let mut properties = BTreeMap::new();
        for check in &self.baseline {
            if !super::valid_target(&check.name, &self.path)
                || properties
                    .insert(check.name.as_str(), check.run.line)
                    .is_some()
            {
                return Err(Reason::UnclearLink);
            }
            if check.run.refuted(&check.name, &self.path, &self.revision)? {
                return Err(Reason::NotReported);
            }
        }
        Ok(properties)
    }

    fn caught(&self, edit: &Edit, properties: &BTreeMap<&str, u32>) -> Result<bool, Reason> {
        if edit.results.len() != properties.len() {
            return Err(Reason::ReportCut);
        }
        let mut seen = BTreeSet::new();
        let mut caught = false;
        for check in &edit.results {
            if !seen.insert(&check.name)
                || properties.get(check.name.as_str()) != Some(&check.run.line)
            {
                return Err(Reason::UnclearLink);
            }
            caught |= check.run.refuted(&check.name, &self.path, &self.revision)?;
        }
        Ok(caught)
    }

    fn uncovered(
        &self,
        stmt: &Statement,
        properties: &BTreeMap<&str, u32>,
    ) -> Result<bool, Reason> {
        let mut wanted: BTreeSet<_> = stmt.planned.iter().collect();
        if wanted.is_empty()
            || wanted.len() != stmt.planned.len()
            || wanted.len() != stmt.edits.len()
        {
            return Err(Reason::ReportCut);
        }
        let mut caught = None;
        let mut skipped = Reason::EquivalentEdits;
        for edit in &stmt.edits {
            if edit.id.trim().is_empty() || !wanted.remove(&edit.id) {
                return Err(Reason::UnclearLink);
            }
            match edit.state.as_str() {
                "invalid" if edit.results.is_empty() => skipped = Reason::InvalidEdit,
                "equivalent" if edit.results.is_empty() => {}
                "unfinished" => return Err(Reason::ReportCut),
                "tested" => {
                    let hit = self.caught(edit, properties)?;
                    caught = Some(hit || caught.unwrap_or(false));
                }
                _ => return Err(Reason::UnknownForm),
            }
        }
        caught.map(|hit| !hit).ok_or(skipped)
    }
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if data.revision != tree || tree.is_empty() {
        return Err(Reason::OtherTree);
    }
    if data.path.len() > 4096
        || data
            .statements
            .len()
            .saturating_mul(data.path.len() + item.len() + data.name.len() + 256)
            > 8 << 20
    {
        return Err(Reason::TooLarge);
    }
    if data.format != 1
        || data.tool != "kani"
        || data.version != "0.69.0"
        || !super::valid_target(&data.name, &data.path)
        || Path::new(&data.path).extension().is_none_or(|s| s != "rs")
        || data.settings.len() != 64
        || !data.settings.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Reason::UnknownForm);
    }
    let properties = data.properties()?;
    let mut seen = BTreeSet::new();
    let mut facts = Vec::new();
    for stmt in &data.statements {
        if stmt.line == 0 || !seen.insert(stmt.line) {
            return Err(Reason::UnclearLink);
        }
        let uncovered = data.uncovered(stmt, &properties)?;
        facts.push(EvidenceFact {
            row: "spec-mutant-coverage".into(),
            item: item.into(),
            path: Some(data.path.clone()),
            name: Some(data.name.clone()),
            line: Some(stmt.line),
            value: f64::from(u8::from(uncovered)),
            base: None,
            unit: None,
            tries: None,
            text: Some("No declared property detected a tested edit to this statement".into()),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ineligible_edits_do_not_establish_coverage() {
        let mut data = Report {
            format: 1,
            name: "units".into(),
            path: "units.rs".into(),
            tool: "kani".into(),
            version: "0.69.0".into(),
            settings: "a".repeat(64),
            revision: "new".into(),
            complete: true,
            baseline: vec![],
            statements: vec![],
        };
        let props = BTreeMap::new();
        assert_eq!(data.properties(), Err(Reason::ReportCut));
        for (state, why) in [
            ("equivalent", Reason::EquivalentEdits),
            ("invalid", Reason::InvalidEdit),
            ("unfinished", Reason::ReportCut),
            ("missing", Reason::UnknownForm),
        ] {
            let stmt = Statement {
                line: 2,
                planned: vec!["offset".into()],
                edits: vec![Edit {
                    id: "offset".into(),
                    state: state.into(),
                    results: vec![],
                }],
            };
            assert_eq!(data.uncovered(&stmt, &props), Err(why));
            data.statements.push(stmt);
        }
        assert_eq!(data.properties(), Err(Reason::ReportCut));
    }
}
