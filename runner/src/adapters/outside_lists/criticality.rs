//! Match published default criticality results to exact versions. Never run a scorer.
use super::fetch::Object;
use super::{EvidenceFact, Reason, versions::day};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
pub(super) const ROW: &str = "ossf-criticality";
const BAD: Reason = Reason::UnknownForm;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    date: String,
    observed: String,
    version: String,
    complete: bool,
    records: Vec<Object<Mapping>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mapping {
    package: String,
    project: String,
    report: Object<Published>,
}
#[derive(Deserialize)]
struct Published {
    repo: Object<Project>,
    default_score: String,
}
#[derive(Deserialize)]
struct Project {
    url: String,
}

pub(super) struct Scores {
    stamp: String,
    entries: BTreeMap<String, Result<String, Reason>>,
}

fn project(url: &str) -> bool {
    let Some((owner, name)) = url
        .strip_prefix("https://github.com/")
        .and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    [owner, name].into_iter().all(|s| {
        !s.is_empty()
            && !matches!(s, "." | "..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    })
}
fn value(text: &str) -> Result<f64, Reason> {
    let (whole, part) = text.split_once('.').ok_or(BAD)?;
    if !matches!(whole, "0" | "1")
        || part.len() != 5
        || !part.bytes().all(|b| b.is_ascii_digit())
        || (whole == "1" && part != "00000")
    {
        return Err(BAD);
    }
    text.parse().map_err(|_error| BAD)
}
fn check(date: &str, observed: &str, version: &str) -> Result<(), Reason> {
    if day(observed)? > day(date)?
        || !version.starts_with('v')
        || cargo_metadata::semver::Version::parse(&version[1..]).is_err()
    {
        return Err(BAD);
    }
    Ok(())
}

impl Scores {
    pub(super) fn open(root: &Path, today: Option<&str>) -> Result<Self, Reason> {
        let data = super::local_export(root, today, "criticality.json")?;
        let list: Export = serde_json::from_slice(&data).map_err(|_error| BAD)?;
        if list.format != 1 {
            return Err(BAD);
        }
        if !list.complete {
            return Err(Reason::PartUnread);
        }
        if today.is_some_and(|date| list.date != date) {
            return Err(Reason::ListTooOld);
        }
        check(&list.date, &list.observed, &list.version)?;
        let stamp = format!("{} {} {}", list.date, list.observed, list.version);
        let mut entries = BTreeMap::new();
        let mut projects = BTreeMap::new();
        for Object(record) in list.records {
            let url = record.report.0.repo.0.url;
            let score = record.report.0.default_score;
            let result = if !project(&url) || record.project != url {
                Err(Reason::UnclearLink)
            } else {
                value(&score)?;
                if projects
                    .insert(url.to_ascii_lowercase(), score.clone())
                    .is_some_and(|previous| previous != score)
                {
                    return Err(Reason::UnclearLink);
                }
                Ok(score)
            };
            entries
                .entry(record.package)
                .and_modify(|previous| *previous = Err(Reason::UnclearLink))
                .or_insert(result);
        }
        Ok(Self { stamp, entries })
    }
    pub(super) fn lookup(&self, item: &str, key: &str) -> Result<EvidenceFact, Reason> {
        let score = self
            .entries
            .get(key)
            .ok_or(Reason::ItemLeftOut)?
            .as_ref()
            .map_err(|reason| *reason)?;
        Ok(EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            name: Some(key.into()),
            unit: Some("criticality".into()),
            value: value(score)?,
            text: Some(format!("{} {score}", self.stamp)),
            base: None,
            line: None,
            path: None,
            tries: None,
        })
    }
}
pub(crate) fn criticality_stamp(fact: &EvidenceFact) -> Result<(&str, &str, &str), Reason> {
    let text = super::record_text(fact, "criticality")?;
    let mut fields = text.split(' ');
    let date = fields.next().ok_or(BAD)?;
    let observed = fields.next().ok_or(BAD)?;
    let version = fields.next().ok_or(BAD)?;
    let score = value(fields.next().ok_or(BAD)?)?;
    check(date, observed, version)?;
    if fields.next().is_some() || fact.value.to_bits() != score.to_bits() {
        return Err(BAD);
    }
    Ok((date, observed, version))
}
