//! Keep only dated individual check results from an existing publication.
use super::{EvidenceFact, Reason, fetch::Object, versions::day};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
pub(super) const ROW: &str = "scorecard";
const BAD: Reason = Reason::UnknownForm;
const WINDOW: usize = 21;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    date: String,
    project: String,
    revision: String,
    complete: bool,
    reports: Vec<Object<Report>>,
}
#[derive(Deserialize)]
struct Report {
    date: String,
    repo: Object<Repo>,
    scorecard: Object<Tool>,
    checks: Vec<Object<Reading>>,
}
#[derive(Deserialize)]
struct Repo {
    name: String,
    commit: String,
}
#[derive(Deserialize, Serialize, PartialEq)]
struct Tool {
    version: String,
    commit: String,
}
#[derive(Deserialize, Serialize)]
struct Reading {
    name: String,
    score: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct History {
    date: String,
    points: Vec<Object<Point>>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Point {
    pub(crate) observed: String,
    pub(crate) revision: String,
    tool: Object<Tool>,
    checks: Vec<Object<Reading>>,
}
fn revision(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn utc(text: &str) -> Result<String, Reason> {
    let time = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))
        .ok_or(BAD)?;
    let parsed = time.parse::<toml::value::Datetime>().map_err(|_bad| BAD)?;
    if time.len() != 19
        || parsed.date.is_none()
        || parsed.time.is_none()
        || parsed.to_string() != time
    {
        return Err(BAD);
    }
    Ok(format!("{time}Z"))
}

impl Point {
    fn check(&self, date: &str) -> Result<(), Reason> {
        let tool = &self.tool.0;
        let version = tool.version.strip_prefix('v').ok_or(BAD)?;
        if !revision(&tool.commit)
            || !revision(&self.revision)
            || cargo_metadata::semver::Version::parse(version).is_err()
            || utc(&self.observed)? != self.observed
            || self.observed[..10] > *date
            || self.checks.is_empty()
        {
            return Err(BAD);
        }
        let mut names = BTreeSet::new();
        for Object(check) in &self.checks {
            let name = &check.name;
            if name.is_empty()
                || name.len() > 128
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                || !name.as_bytes()[0].is_ascii_alphanumeric()
                || !(-1..=10).contains(&check.score)
                || !names.insert(name.to_ascii_lowercase())
            {
                return Err(BAD);
            }
        }
        Ok(())
    }
    pub(crate) fn version(&self) -> &str {
        &self.tool.0.version
    }
    pub(crate) fn readings(&self) -> impl Iterator<Item = (&str, i32)> {
        self.checks
            .iter()
            .map(|Object(check)| (check.name.as_str(), check.score))
    }
}
impl History {
    fn validate(&self, today: Option<&str>) -> Result<(), Reason> {
        day(&self.date)?;
        if today.is_some_and(|date| date != self.date) {
            return Err(Reason::ListTooOld);
        }
        if self.points.is_empty() {
            return Err(Reason::NotReported);
        }
        for Object(p) in &self.points {
            p.check(&self.date)?;
        }
        if self
            .points
            .windows(2)
            .any(|p| p[0].0.observed <= p[1].0.observed)
        {
            return Err(Reason::UnclearLink);
        }
        Ok(())
    }
    fn count(&self) -> Result<f64, Reason> {
        u32::try_from(self.points.len())
            .map(f64::from)
            .map_err(|_range| BAD)
    }
    pub(crate) fn read(fact: &EvidenceFact, today: Option<&str>) -> Result<Self, Reason> {
        let result: Self = super::json_record(fact, "reports")?;
        if result.points.len() > WINDOW || result.count()?.to_bits() != fact.value.to_bits() {
            return Err(BAD);
        }
        result.validate(today)?;
        Ok(result)
    }
    pub(crate) fn points(&self) -> impl Iterator<Item = &Point> {
        self.points.iter().map(|Object(point)| point)
    }
    pub(crate) fn comparable(&self) -> impl Iterator<Item = &Point> {
        self.points()
            .skip(1)
            .take_while(|p| p.tool.0 == self.points[0].0.tool.0)
    }
}

pub(super) fn load(root: &Path, today: Option<&str>, item: &str) -> Result<EvidenceFact, Reason> {
    let data = super::local_export(root, today, "scorecard.json")?;
    let list: Export = serde_json::from_slice(&data).map_err(|_error| BAD)?;
    if list.format != 1 || !super::criticality::project(&format!("https://{}", list.project)) {
        return Err(BAD);
    }
    if !list.complete {
        return Err(Reason::PartUnread);
    }
    let mut history = History {
        date: list.date,
        points: Vec::new(),
    };
    for Object(report) in list.reports {
        if report.repo.0.name != list.project {
            return Err(Reason::UnclearLink);
        }
        history.points.push(Object(Point {
            observed: utc(&report.date)?,
            revision: report.repo.0.commit,
            tool: report.scorecard,
            checks: report.checks,
        }));
    }
    history
        .points
        .sort_unstable_by(|a, b| b.0.observed.cmp(&a.0.observed));
    history.validate(today)?;
    if history.points[0].0.revision != list.revision {
        return Err(Reason::UnclearLink);
    }
    history.points.truncate(WINDOW);
    Ok(EvidenceFact {
        row: ROW.into(),
        item: item.into(),
        name: Some("project".into()),
        unit: Some("reports".into()),
        value: history.count()?,
        text: Some(serde_json::to_string(&history).map_err(|_error| BAD)?),
        base: None,
        line: None,
        path: None,
        tries: None,
    })
}
