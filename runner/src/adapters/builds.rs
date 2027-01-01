//! Read the shipping set staged by a trusted build, separately for each revision.
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room, project_root};
use crate::engine::{answer::Reason, read_plain};
use crate::exit::HarnessError;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
fn ready(root: &Path, marker: &str) -> Result<(), Reason> {
    match root.join(marker).symlink_metadata() {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(Reason::NotRecorded),
    }
}

mod answer;
pub(super) use answer::respond;
pub(super) use inputs::encode;
mod inputs;
pub(crate) use inputs::Observation;
mod repeat;
mod scripts;
mod targets;
#[cfg(test)]
mod tests;

pub(super) const ADAPTER: Builds = Builds;
#[derive(Debug)]
pub(super) struct Builds;
const REPEAT: &str = "reproducible-build";
const TARGETS: &str = "builds-per-target";
const SCRIPT: &str = "script-size";
const ROW: &str = "shipped-size";
const BAD: Reason = Reason::UnknownForm;
type Sizes = (u64, Vec<u64>);
type Records<T = Sizes> = BTreeMap<String, Result<T, Reason>>;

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
pub(super) fn checkout(
    root: &Path,
    expected: Option<&str>,
) -> Result<(String, std::path::PathBuf), Reason> {
    use crate::git;
    if !git::is_checkout_root(root).unwrap_or(false) {
        return Err(Reason::OtherTree);
    }
    let (Some(head), true) = git::head_and_clean(root).map_err(|_error| Reason::Unreadable)? else {
        return Err(Reason::OtherTree);
    };
    if expected.is_some_and(|tree| tree != head) {
        return Err(Reason::OtherTree);
    }
    let folder = git::own_dir(root)
        .map_err(|_error| Reason::Unreadable)?
        .join("harness");
    directory(&folder)?;
    Ok((head, folder))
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

fn receipt<T: serde::de::DeserializeOwned>(root: &Path, file: &str) -> Result<T, Reason> {
    directory(root)?;
    let path = root.join(file);
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(Reason::NotRecorded);
    }
    serde_json::from_slice(&read_plain(&path)?).map_err(|_error| BAD)
}

// A failed build blocks reuse of an older report for the same revisions.
pub(super) fn published<T: serde::de::DeserializeOwned>(
    root: &Path,
    stem: &str,
) -> Result<T, Reason> {
    let pending = format!("{stem}.pending");
    ready(root, &pending)?;
    let data = receipt(root, &format!("{stem}.json"))?;
    ready(root, &pending)?;
    Ok(data)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckReport<T> {
    format: u32,
    producer: String,
    complete: bool,
    head: String,
    bases: Vec<String>,
    checks: Vec<T>,
}

pub(super) fn checked<'a, T: serde::de::DeserializeOwned>(
    root: &Path,
    stem: &str,
    producer: &str,
    head: &str,
    bases: &'a [String],
) -> Result<(BTreeSet<&'a str>, Vec<T>), Reason> {
    let report: CheckReport<T> = published(root, stem)?;
    let prior = revisions(head, bases, &report.head, &report.bases)?;
    supported(report.format, &report.producer, producer)?;
    if !report.complete || !(1..=40_960).contains(&report.checks.len()) {
        return Err(BAD);
    }
    Ok((prior, report.checks))
}

fn supported(format: u32, producer: &str, wanted: &str) -> Result<(), Reason> {
    if format == 1 && producer == wanted {
        Ok(())
    } else {
        Err(BAD)
    }
}

fn revisions<'a>(
    head: &str,
    bases: &'a [String],
    reported: &str,
    prior: &[String],
) -> Result<BTreeSet<&'a str>, Reason> {
    let ids: BTreeSet<_> = bases.iter().map(String::as_str).collect();
    if head != reported
        || bases != prior
        || !(1..=4).contains(&bases.len())
        || ids.len() != bases.len()
    {
        return Err(BAD);
    }
    Ok(ids)
}

fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records, Reason> {
    let report: Manifest = receipt(root, "sizes.json")?;
    let revisions = revisions(head, bases, &report.head, &report.bases)?;
    if report.format != 1 || !report.complete || !(1..=8192).contains(&report.artifacts.len()) {
        return Err(BAD);
    }
    grouped(
        head,
        &revisions,
        report.artifacts,
        |f| (&f.revision, &f.item),
        |files| compare(root, head, bases, files),
    )
}

fn version(text: &str, counts: std::ops::RangeInclusive<usize>) -> bool {
    let mut parts = text.split('.');
    counts.contains(&parts.clone().count())
        && parts.all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn grouped<T, V>(
    head: &str,
    prior: &BTreeSet<&str>,
    files: Vec<T>,
    key: impl Fn(&T) -> (&str, &str),
    compare: impl Fn(&BTreeMap<String, T>) -> Result<V, Reason>,
) -> Result<Records<V>, Reason> {
    let mut items = BTreeMap::new();
    for file in files {
        let (revision, item) = key(&file);
        if revision != head && !prior.contains(revision) {
            return Err(Reason::OtherTree);
        }
        let group = items.entry(item.to_owned()).or_insert_with(BTreeMap::new);
        if group.insert(revision.to_owned(), file).is_some() {
            return Err(BAD);
        }
    }
    Ok(items
        .into_iter()
        .map(|(item, artifacts)| (item, compare(&artifacts)))
        .collect())
}
#[cfg(test)]
mod inputs_tests;
