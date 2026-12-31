//! Local Cargo Vet records for the built-in deployment criterion.
use super::Reason;
use crate::engine::Work;
use crate::engine::answer::Amount;
use crate::formats::LockFile;
use cargo_metadata::semver::Version;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

type Records = HashMap<String, Vec<Record>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(rename = "cargo-vet")]
    tool: Tool,
    #[serde(default)]
    exemptions: Records,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    version: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Audits {
    audits: Records,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: Option<String>,
    delta: Option<String>,
    criteria: Criteria,
    until: Option<String>,
    #[serde(rename = "who")]
    _who: Option<Criteria>,
    #[serde(rename = "notes")]
    _notes: Option<String>,
    #[serde(rename = "suggest")]
    _suggest: Option<bool>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Criteria {
    Single(String),
    Multiple(Vec<String>),
}
impl Record {
    fn active(&self, today: &str) -> Result<bool, Reason> {
        let criteria = match &self.criteria {
            Criteria::Single(value) => std::slice::from_ref(value),
            Criteria::Multiple(values) => values.as_slice(),
        };
        if criteria != ["safe-to-deploy"] {
            return Err(Reason::UnknownForm);
        }
        let Some(until) = self.until.as_deref() else {
            return Ok(true);
        };
        let date = until
            .parse::<toml::value::Datetime>()
            .map_err(|_syntax| Reason::UnknownForm)?;
        if date.date.is_none() || date.time.is_some() || date.to_string() != until {
            return Err(Reason::UnknownForm);
        }
        Ok(until >= today)
    }
}

fn version(text: &str) -> Result<&str, Reason> {
    Version::parse(text).map_err(|_syntax| Reason::UnknownForm)?;
    Ok(text)
}

type Edges<'a> = HashMap<&'a str, Vec<&'a str>>;

fn reach<'a>(
    mut todo: Vec<&'a str>,
    edges: &Edges<'a>,
    work: &Work,
) -> Result<HashSet<&'a str>, Reason> {
    let mut seen = HashSet::new();
    while let Some(node) = todo.pop() {
        work.draw(1)?;
        if seen.insert(node)
            && let Some(next) = edges.get(node)
        {
            work.draw(next.len() as u64)?;
            todo.extend(next);
        }
    }
    Ok(seen)
}

fn counts(
    locked: &HashSet<&str>,
    audits: &[Record],
    exemptions: &[Record],
    today: &str,
    work: &Work,
) -> Result<(u64, u64), Reason> {
    let mut roots = Vec::new();
    let mut forward = Edges::new();
    let mut reverse = Edges::new();
    for record in audits {
        work.draw(1)?;
        let current = record.active(today)?;
        match (record.version.as_deref(), record.delta.as_deref()) {
            (Some(full), None) => {
                let key = version(full)?;
                if current {
                    roots.push(key);
                }
            }
            (None, Some(delta)) => {
                let (from, to) = delta.split_once("->").ok_or(Reason::UnknownForm)?;
                let (left, right) = (version(from.trim())?, version(to.trim())?);
                if current {
                    forward.entry(left).or_default().push(right);
                    reverse.entry(right).or_default().push(left);
                }
            }
            _ => return Err(Reason::UnknownForm),
        }
    }
    // A chain rooted at an exemption is only partially vetted, even if its
    // final edge is an audit. Count the exemption once across all targets.
    let vetted = reach(roots, &forward, work)?;
    let needed = reach(locked.iter().copied().collect(), &reverse, work)?;
    let mut exceptions = HashSet::new();
    for record in exemptions {
        work.draw(1)?;
        let key = version(record.version.as_deref().ok_or(Reason::UnknownForm)?)?;
        if record.delta.is_some() {
            return Err(Reason::UnknownForm);
        }
        if record.active(today)? && needed.contains(key) {
            exceptions.insert(key);
        }
    }
    Ok((
        vetted.intersection(locked).count() as u64,
        exceptions.len() as u64,
    ))
}

pub(super) fn measure(
    lock: &LockFile,
    config: &str,
    audits: &str,
    today: &str,
    work: &Work,
) -> Result<[Amount; 2], Reason> {
    let config: Config = toml::from_str(config).map_err(|_syntax| Reason::UnknownForm)?;
    let audits: Audits = toml::from_str(audits).map_err(|_syntax| Reason::UnknownForm)?;
    if config.tool.version != "0.10" {
        return Err(Reason::UnknownForm);
    }
    let mut packages = HashMap::<&str, HashSet<&str>>::new();
    let mut names = Vec::new();
    for p in &lock.packages {
        work.draw(1)?;
        let Some(source) = &p.source else {
            continue;
        };
        if !super::super::inventory::registry("cargo", source) {
            return Err(Reason::UnclearLink);
        }
        let selected = packages.entry(&p.name).or_insert_with(|| {
            names.push(p.name.as_str());
            HashSet::new()
        });
        selected.insert(version(&p.version)?);
    }
    let (mut part, mut whole, mut count) = (0, 0, 0);
    for name in names {
        let locked = packages.get(name).ok_or(Reason::UnknownForm)?;
        let review = audits.audits.get(name).map_or(&[][..], Vec::as_slice);
        let exempt = config.exemptions.get(name).map_or(&[][..], Vec::as_slice);
        let (full, exceptions) = counts(locked, review, exempt, today, work)?;
        part += full;
        whole += locked.len() as u64;
        count += exceptions;
    }
    Ok([Amount::Count(count), Amount::Share { part, whole }])
}
