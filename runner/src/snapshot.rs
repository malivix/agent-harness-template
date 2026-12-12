//! The change set of a checkout with no version control (design D-4).
//!
//! Each tier saves the SHA-256 of each file after a successful complete run.
//! A tier sees additions, edits and removals since its own last success.
//! Without a usable snapshot, every current file counts as changed.
//!
//! The walk skips the folders of [`crate::walk::SKIPPED`] and the tool caches of
//! [`CACHE_FOLDERS`], so a `__pycache__` file a step writes never shows as a change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;
use crate::verify::plan::Tier;
use crate::walk;

/// The fast snapshot. Untiered checks read this file without advancing it.
pub const FILE: &str = ".harness/state/snapshot.json";

// Version 1 was shared. It cannot prove which tier saw the files.
const VERSION: u32 = 2;

pub(crate) fn file(tier: Tier) -> &'static str {
    match tier {
        Tier::Fast => FILE,
        Tier::Full => ".harness/state/snapshot-full.json",
        Tier::Scheduled => ".harness/state/snapshot-scheduled.json",
    }
}

/// Cache folders, at any depth, that the snapshot leaves out.
pub const CACHE_FOLDERS: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "node_modules",
    ".venv",
];

/// The file as it stands in JSON.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// Version 2 has a separate file for each tier.
    pub version: u32,
    /// The lowercase hex SHA-256 of each file, by its path relative to the root with `/`.
    pub files: BTreeMap<String, String>,
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check that the folder and .harness/state are readable and writable".to_owned(),
    }
}

/// The digest of every file the snapshot covers under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when a folder or file cannot be read.
pub fn take(root: &Path) -> Result<Snapshot, HarnessError> {
    let mut files = BTreeMap::new();
    for path in walk::files(root, &["**"])? {
        let cached = path
            .components()
            .any(|part| CACHE_FOLDERS.iter().any(|cache| part.as_os_str() == *cache));
        if cached {
            continue;
        }
        let bytes = std::fs::read(root.join(&path))
            .map_err(|error| environment(format!("cannot read {}: {error}", path.display())))?;
        let key = path.to_string_lossy().replace('\\', "/");
        files.insert(key, crate::sha256::hex(&bytes));
    }
    Ok(Snapshot {
        version: VERSION,
        files,
    })
}

/// The last successful fast snapshot, if the format is current.
#[must_use]
pub fn read(root: &Path) -> Option<Snapshot> {
    read_for(root, Tier::Fast)
}

fn read_for(root: &Path, tier: Tier) -> Option<Snapshot> {
    let text = std::fs::read_to_string(root.join(file(tier))).ok()?;
    let old: Snapshot = serde_json::from_str(&text).ok()?;
    (old.version == VERSION).then_some(old)
}

/// Writes `snapshot` to [`FILE`] under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub fn write(root: &Path, snapshot: &Snapshot) -> Result<(), HarnessError> {
    write_for(root, Tier::Fast, snapshot)
}

pub(crate) fn write_for(root: &Path, tier: Tier, snapshot: &Snapshot) -> Result<(), HarnessError> {
    let path = root.join(file(tier));
    let json = serde_json::to_string_pretty(snapshot)
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    }
    std::fs::write(&path, format!("{json}\n"))
        .map_err(|error| environment(format!("cannot write {}: {error}", path.display())))
}

/// The paths that differ between `old` and `new`: added, changed or removed, sorted.
#[must_use]
pub fn changed(old: &Snapshot, new: &Snapshot) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = new
        .files
        .iter()
        .filter(|(path, digest)| old.files.get(*path) != Some(*digest))
        .map(|(path, _)| PathBuf::from(path))
        .collect();
    paths.extend(
        old.files
            .keys()
            .filter(|path| !new.files.contains_key(*path))
            .map(PathBuf::from),
    );
    paths.sort();
    paths
}

/// The changed files of the checkout at `root` against the last fast snapshot, and the snapshot
/// taken now. With no snapshot every file is changed.
///
/// # Errors
///
/// Returns the error of [`take`].
pub fn change_set(root: &Path) -> Result<(Vec<PathBuf>, Snapshot), HarnessError> {
    change_set_for(root, Tier::Fast)
}

pub(crate) fn change_set_for(
    root: &Path,
    tier: Tier,
) -> Result<(Vec<PathBuf>, Snapshot), HarnessError> {
    let now = take(root)?;
    let changed = match read_for(root, tier) {
        Some(old) => changed(&old, &now),
        None => now.files.keys().map(PathBuf::from).collect(),
    };
    Ok((changed, now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn first_run_changes_everything_then_only_edits() {
        let fixture = Fixture::new("snapshot_change_set");
        fixture.write("a.py", "print(1)\n");
        fixture.write("pkg/b.py", "x = 1\n");
        fixture.write("pkg/__pycache__/b.pyc", "junk");
        fixture.write(".harness/out/quality/x.json", "{}");
        let (first, snapshot) = change_set(fixture.root()).unwrap();
        assert_eq!(first, [PathBuf::from("a.py"), PathBuf::from("pkg/b.py")]);
        write(fixture.root(), &snapshot).unwrap();
        let (none, _) = change_set(fixture.root()).unwrap();
        assert!(none.is_empty(), "{none:?}");
        fixture.write("pkg/b.py", "x = 2\n");
        fixture.write("c.py", "\n");
        std::fs::remove_file(fixture.root().join("a.py")).unwrap();
        let (edits, _) = change_set(fixture.root()).unwrap();
        assert_eq!(
            edits,
            [
                PathBuf::from("a.py"),
                PathBuf::from("c.py"),
                PathBuf::from("pkg/b.py")
            ]
        );
    }
}
