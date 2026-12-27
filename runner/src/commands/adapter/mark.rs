//! `harness adapter mark <file>`: writes the marks of a review into the ledger.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

use crate::commands::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::ledger::verdicts::{self, FindingKey, Mark, Marker, Verdict};
use crate::ledger::{root_for, session_of};
use crate::measures::Catalog;
use crate::verify::logs;
use crate::{clock, git, repo};

/// What a skill writes. The time comes from the clock, so nobody can date a mark back.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Given {
    row: String,
    key: FindingKey,
    tree: String,
    by: Marker,
    mark: Verdict,
    session: Option<String>,
}

/// Reads the marks in `file`, one JSON object on each line. One wrong line stops all of them.
pub(super) fn run(file: &str) -> Result<Report, HarnessError> {
    let text = std::fs::read_to_string(file).map_err(|error| HarnessError::Environment {
        what: format!("cannot read {file}: {error}"),
        install: "name a file with one mark on each line".to_owned(),
    })?;
    let vars: Vec<_> = std::env::vars_os().collect();
    let marks = marks(&text, session_of(&vars).as_deref())?;
    add(&repo::toplevel()?, &marks)
}

/// Writes them when each is about a finding that a run of this checkout reported, so that nobody
/// lowers a row with findings that never were.
fn add(root: &Path, marks: &[Mark]) -> Result<Report, HarnessError> {
    let reported = reported(root)?;
    for mark in marks {
        let of_row = reported.get(&mark.row);
        if !of_row.is_some_and(|keys| keys.contains(&mark.key.0)) {
            return Err(HarnessError::Usage(format!(
                "no run of this checkout reported the finding {} of `{}`; run `harness verify` \
                 and take the key from its profile.json",
                mark.key.0, mark.row
            )));
        }
        if !git::has_object(root, &mark.tree)? {
            return Err(HarnessError::Usage(format!(
                "this repository has no commit or tree {}",
                mark.tree
            )));
        }
    }
    verdicts::add(&root_for(root), marks)?;
    Ok(Report {
        lines: vec![format!("marks written: {}", marks.len())],
        code: ExitCode::Success,
    })
}

/// The parts of `profile.json` that a mark needs.
#[derive(Deserialize)]
struct Profile {
    rows: Vec<ProfileRow>,
}

#[derive(Deserialize)]
struct ProfileRow {
    row: String,
    #[serde(default)]
    found: Vec<ProfileFinding>,
}

#[derive(Deserialize)]
struct ProfileFinding {
    key: String,
}

/// The keys of all findings in the profiles of this checkout, by row. A profile that cannot be
/// read has none.
fn reported(root: &Path) -> Result<BTreeMap<String, BTreeSet<String>>, HarnessError> {
    let mut all: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let parent = logs::verify_folder(root);
    if !parent.is_dir() {
        return Ok(all);
    }
    for folder in logs::run_folders(&parent)? {
        let text = std::fs::read(folder.join("profile.json"));
        let profile = text
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok());
        let rows = profile.map_or_else(Vec::new, |profile: Profile| profile.rows);
        for row in rows {
            let keys = row.found.into_iter().map(|finding| finding.key);
            all.entry(row.row).or_default().extend(keys);
        }
    }
    Ok(all)
}

fn marks(text: &str, session: Option<&str>) -> Result<Vec<Mark>, HarnessError> {
    let catalog = Catalog::load()?;
    let at = i64::try_from(clock::now()).unwrap_or(i64::MAX);
    let mut marks = Vec::new();
    for (line, number) in text.lines().zip(1..) {
        if line.trim().is_empty() {
            continue;
        }
        let wrong = |why: &str| HarnessError::Usage(format!("mark in line {number}: {why}"));
        let given: Given = serde_json::from_str(line).map_err(|error| wrong(&error.to_string()))?;
        if catalog.find(&given.row).is_none() {
            return Err(wrong(&format!("no measure has the name `{}`", given.row)));
        }
        if !is_hash(&given.key.0) {
            return Err(wrong("`key` is not a key of `profile.json`"));
        }
        if !git::is_object_id(&given.tree) {
            return Err(wrong("`tree` is no full Git object ID"));
        }
        marks.push(Mark {
            row: given.row,
            key: given.key,
            tree: given.tree,
            by: given.by,
            verdict: given.mark,
            session: given.session.or_else(|| session.map(str::to_owned)),
            at,
        });
    }
    if marks.is_empty() {
        return Err(HarnessError::Usage("the file has no mark".to_owned()));
    }
    Ok(marks)
}

fn is_hash(text: &str) -> bool {
    let is_digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    text.len() == 64 && text.bytes().all(is_digit)
}

#[cfg(test)]
mod tests;
