//! Read the shipping set staged by a trusted build, separately for each revision.
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room, project_root};
use crate::engine::{answer::Reason, read_plain};
use crate::exit::HarnessError;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
mod answer;
mod scripts;
#[cfg(test)]
mod tests;

pub(super) const ADAPTER: Builds = Builds;
#[derive(Debug)]
pub(super) struct Builds;
const SCRIPT: &str = "script-size";
const ROW: &str = "shipped-size";
const BAD: Reason = Reason::UnknownForm;
type Sizes = (u64, Vec<u64>);
type Records = BTreeMap<String, Result<Sizes, Reason>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    complete: bool,
    head: String,
    bases: Vec<String>,
    artifacts: Vec<Artifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    revision: String,
    item: String,
    settings: Settings,
    bytes: u64,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Settings {
    target: String,
    compiler: String,
    version: String,
    options: Vec<String>,
    format: String,
    kind: Kind,
}
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Package,
    Stripped,
}

fn component(word: &str) -> bool {
    !matches!(word, "" | "." | "..")
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}
fn directory(path: &Path) -> Result<(), Reason> {
    if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        Ok(())
    } else {
        Err(Reason::NotRecorded)
    }
}
impl Artifact {
    fn size(&self, root: &Path) -> Result<u64, Reason> {
        let mut path = root.join(&self.revision);
        let settings = &self.settings;
        if self.item.len() > 512
            || !component(&self.revision)
            || !component(&settings.target)
            || !component(&settings.format)
            || !component(&settings.compiler)
            || !component(&settings.version)
            || self.item.split_once('/').map(|(target, _)| target) != Some(&settings.target)
            || settings
                .options
                .iter()
                .any(|o| o.trim().is_empty() || o.contains(char::is_control))
        {
            return Err(BAD);
        }
        for part in self.item.split('/') {
            if !component(part) {
                return Err(BAD);
            }
            directory(&path)?;
            path.push(part);
        }
        let info = path
            .symlink_metadata()
            .map_err(|_error| Reason::NotRecorded)?;
        if !info.is_file()
            || info.len() == 0
            || info.len() >= 9_000_000_000_000_000
            || info.len() != self.bytes
        {
            return Err(BAD);
        }
        Ok(info.len())
    }
}

fn compare(
    root: &Path,
    head: &str,
    bases: &[String],
    records: &BTreeMap<String, Artifact>,
) -> Result<Sizes, Reason> {
    let current = records.get(head).ok_or(Reason::ItemLeftOut)?;
    let now = current.size(root)?;
    let mut previous = Vec::new();
    for revision in bases {
        let artifact = records.get(revision).ok_or(Reason::NoBaseReport)?;
        if artifact.settings != current.settings {
            return Err(Reason::UnclearLink);
        }
        previous.push(artifact.size(root)?);
    }
    Ok((now, previous))
}

fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records, Reason> {
    directory(root)?;
    let file = root.join("sizes.json");
    if !file.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(Reason::NotRecorded);
    }
    let report: Manifest = serde_json::from_slice(&read_plain(&file)?).map_err(|_error| BAD)?;
    if report.format != 1
        || !report.complete
        || report.head != head
        || report.bases != bases
        || bases.is_empty()
        || bases.len() > 4
        || report.artifacts.is_empty()
        || report.artifacts.len() > 8192
    {
        return Err(BAD);
    }
    let revisions: BTreeSet<_> = bases.iter().map(String::as_str).collect();
    if revisions.len() != bases.len() {
        return Err(BAD);
    }
    let mut items = BTreeMap::new();
    for artifact in report.artifacts {
        if artifact.revision != head && !revisions.contains(artifact.revision.as_str()) {
            return Err(Reason::OtherTree);
        }
        let group = items
            .entry(artifact.item.clone())
            .or_insert_with(BTreeMap::new);
        if group.insert(artifact.revision.clone(), artifact).is_some() {
            return Err(BAD);
        }
    }
    Ok(items
        .into_iter()
        .map(|(item, artifacts)| (item, compare(root, head, bases, &artifacts)))
        .collect())
}
