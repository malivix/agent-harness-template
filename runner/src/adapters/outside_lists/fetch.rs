//! The explicit import step. No checkout file can supply a release date.
mod object;
use super::versions::{Choice, History, Release};
use crate::checks::{CheckContext, CheckOutput, CheckRun};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use crate::store::{self, Key, StoreFolder, codec::outside};
pub(super) use object::Object;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub(super) const SOURCE: &str = "registry-releases-v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Export {
    format: u32,
    date: String,
    complete: bool,
    packages: Vec<Object<Package>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    registry: String,
    name: String,
    #[serde(deserialize_with = "object::releases")]
    releases: Vec<Release>,
}

pub(super) fn records(bytes: &[u8], today: &str) -> Result<BTreeMap<Key, Vec<u8>>, Reason> {
    let Object(list): Object<Export> =
        serde_json::from_slice(bytes).map_err(|_bad| Reason::UnknownForm)?;
    if list.format != 1 || list.packages.is_empty() || !list.complete {
        return Err(Reason::PartUnread);
    }
    if list.date.as_str() < today {
        return Err(Reason::ListTooOld);
    }
    if list.date != today {
        return Err(Reason::UnknownForm);
    }
    let mut names = HashSet::new();
    let mut rows = BTreeMap::new();
    let mut left = store::STORE_BYTES;
    for Object(package) in list.packages {
        let name = crate::measures::registry_name(&package.registry, &package.name)?;
        if !names.insert(name.clone()) {
            return Err(Reason::UnclearLink);
        }
        let history = History::read(&package.releases, today)?;
        let latest = history.target(Choice::Latest).unwrap_or_default();
        let eligible = history.target(Choice::OlderThanAWeek).unwrap_or_default();
        for release in &package.releases {
            // Bound the work of repeating one long package name for every release.
            let size = (name.len() + release.version.len() + 1) as u64;
            left = left.checked_sub(size).ok_or(Reason::TooLarge)?;
            let key = Key::of_name(&format!("{name}@{}", release.version));
            let fields = [
                release.date.clone(),
                latest.to_owned(),
                eligible.to_owned(),
                release.stable.to_string(),
                release.withdrawn.to_string(),
            ];
            let row = outside::encode(&fields).map_err(|_bad| Reason::TooLarge)?;
            if rows.insert(key, row).is_some() {
                return Err(Reason::UnclearLink);
            }
        }
    }
    Ok(rows)
}

fn import(git_folder: &Path, today: &str) -> Result<usize, Reason> {
    let folder = git_folder.join("harness");
    if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err(Reason::Unreadable);
    }
    let bytes = crate::engine::read_plain(&folder.join("releases.json"))?;
    let rows = records(&bytes, today)?;
    let store = StoreFolder::below(git_folder);
    let read = || store::newest_since(&store, SOURCE, today).map_err(|_fault| Reason::Unreadable);
    let matches = |s: &store::Snapshot| {
        s.date == today
            && s.rows.len() == rows.len()
            && rows
                .iter()
                .all(|(k, v)| s.rows.get(k) == Some(v.as_slice()))
    };
    if let Some(old) = read()? {
        return matches(&old)
            .then_some(rows.len())
            .ok_or(Reason::UnclearLink);
    }
    store::publish_snapshot(&store, SOURCE, today, &rows).map_err(|_fault| Reason::Unreadable)?;
    if !read()?.as_ref().is_some_and(matches) {
        return Err(Reason::ChangedMeanwhile);
    }
    Ok(rows.len())
}

/// Imports only from a named verify step, never from a check run on its own.
pub(crate) fn fetch_lists(
    ctx: &CheckContext<'_>,
    run: &mut CheckRun,
) -> Result<CheckOutput, HarnessError> {
    if run.run_dir.is_none() {
        return Err(HarnessError::Usage(
            "use `harness verify fetch-lists`".into(),
        ));
    }
    let no_git = || HarnessError::Environment {
        what: "release lists need a Git checkout".into(),
        install: "run the import in the repository that uses the dates".into(),
    };
    if !crate::vcs::is_git(ctx.root, ctx.project) || !crate::git::is_checkout_root(ctx.root)? {
        return Err(no_git());
    }
    let (_, git) = crate::git::folders(ctx.root).ok_or_else(no_git)?;
    let stamp = crate::clock::utc_time(crate::clock::now());
    let today = &stamp[..10];
    let count = import(&git, today).map_err(|reason| HarnessError::Environment {
        what: format!("cannot import the release list for {today} ({reason})"),
        install:
            "provide one complete export in harness/releases.json under the shared Git directory"
                .into(),
    })?;
    Ok(CheckOutput {
        examined: count as u64,
        note: Some(format!("imported {count} release dates for {today}")),
        ..CheckOutput::default()
    }
    .whole())
}

#[cfg(test)]
mod tests;
