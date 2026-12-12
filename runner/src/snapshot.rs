//! The change set of a checkout with no version control (design D-4).
//!
//! Each tier saves the SHA-256 of each file after a successful complete run.
//! A tier sees additions, edits and removals since its own last success.
//! Without a usable snapshot, every current file counts as changed.
//!
//! The walk skips the folders of [`crate::walk::SKIPPED`] and the tool caches of
//! [`CACHE_FOLDERS`], so a `__pycache__` file a step writes never shows as a change.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::exit::HarnessError;
use crate::verify::plan::Tier;
use crate::walk;

/// The fast snapshot. Untiered checks read this file without advancing it.
pub const FILE: &str = ".harness/state/snapshot.json";

// Version 1 was shared. Version 2 could merge distinct paths into one key.
const VERSION: u32 = 3;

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
    /// Version 3 keeps distinct UTF-8 paths in each tier.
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
    let mut buffer = Vec::new();
    for path in walk::files(root, &["**"])? {
        let cached = path
            .components()
            .any(|part| CACHE_FOLDERS.iter().any(|cache| part.as_os_str() == *cache));
        if cached {
            continue;
        }
        // A replacement character could merge two different file names.
        if path.to_str().is_none() {
            return Err(HarnessError::Environment {
                what: format!("cannot record a path outside UTF-8: {}", path.display()),
                install: "use a UTF-8 file name and repeat verification".to_owned(),
            });
        }
        let digest = std::fs::File::open(root.join(&path))
            .and_then(|file| crate::sha256::reader_hex(file, &mut buffer))
            .map_err(|error| environment(format!("cannot read {}: {error}", path.display())))?;
        let key = walk::path_text(&path);
        files.insert(key, digest);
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
        .ok()
        .flatten()
        .filter(|old| old.version == VERSION)
}

/// Keep a read or parse error distinct from the absence of a snapshot.
/// The current file list alone cannot identify earlier removals.
fn read_for(root: &Path, tier: Tier) -> std::io::Result<Option<Snapshot>> {
    let path = root.join(file(tier));
    let bytes = match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Some(std::fs::read(&path)?),
        Ok(_) => return Err(std::io::Error::other("expected a regular snapshot file")),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if pending(root, tier).try_exists()? {
        return Err(std::io::Error::other("snapshot publication incomplete"));
    }
    bytes
        .map(|data| Ok(serde_json::from_slice(&data)?))
        .transpose()
}

/// A verifier can stop between the two renames. While this marker exists,
/// the snapshot cannot justify a skip, even if it is complete JSON.
pub(crate) fn pending(root: &Path, tier: Tier) -> PathBuf {
    root.join(file(tier)).with_extension("pending")
}

fn mark_pending(path: &Path) -> Result<(), HarnessError> {
    match std::fs::File::create_new(path) {
        Ok(_) => Ok(()),
        Err(error)
            if error.kind() == ErrorKind::AlreadyExists
                && path.symlink_metadata().is_ok_and(|meta| meta.is_file()) =>
        {
            Ok(())
        }
        Err(error) => Err(environment(format!(
            "cannot mark {}: {error}",
            path.display()
        ))),
    }
}

/// Writes `snapshot` to [`FILE`] under `root`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the file cannot be written.
pub fn write(root: &Path, snapshot: &Snapshot) -> Result<(), HarnessError> {
    write_after(root, Tier::Fast, snapshot, || Ok(()))
}

/// Mark a staged replacement just before its rename. A failed gate
/// publication leaves this marker for the next run to detect.
pub(crate) fn stage(root: &Path, tier: Tier, snapshot: &Snapshot) -> Result<(), HarnessError> {
    write_after(root, tier, snapshot, || mark_pending(&pending(root, tier)))
}

fn write_after(
    root: &Path,
    tier: Tier,
    snapshot: &Snapshot,
    before_publish: impl FnOnce() -> Result<(), HarnessError>,
) -> Result<(), HarnessError> {
    let path = root.join(file(tier));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| environment(format!("cannot create {}: {error}", folder.display())))?;
    }
    crate::swap::replace_json_after(
        &path,
        "check that .harness/state is writable and repeat verification",
        snapshot,
        before_publish,
    )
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
    let selection = change_set_for(root, Tier::Fast)?;
    Ok((selection.changed, selection.taken))
}

/// The current snapshot and how much of the previous history we can use.
pub(crate) struct Selection {
    pub changed: Vec<PathBuf>,
    pub taken: Snapshot,
    pub recover: bool,
}

pub(crate) fn change_set_for(root: &Path, tier: Tier) -> Result<Selection, HarnessError> {
    let now = take(root)?;
    let previous = read_for(root, tier);
    let recover = match &previous {
        Ok(Some(old)) => !matches!(old.version, 1 | 2 | VERSION),
        Ok(None) => false,
        Err(_) => true,
    };
    let changed = match previous.unwrap_or_default() {
        Some(old) if old.version == VERSION => changed(&old, &now),
        Some(old) if old.version == 2 => {
            // The old names can select checks for removed files. An old digest
            // cannot prove that the file at a matching path is unchanged.
            let mut paths: Vec<_> = old
                .files
                .keys()
                .chain(now.files.keys())
                .map(PathBuf::from)
                .collect();
            paths.sort();
            paths.dedup();
            paths
        }
        Some(_) | None => now.files.keys().map(PathBuf::from).collect(),
    };
    Ok(Selection {
        changed,
        taken: now,
        recover,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn snapshot_digests_cross_chunk_and_padding_boundaries() {
        let fixture = Fixture::new("snapshot_large_files");
        // Reference digests from Python hashlib.sha256(b"a" * count).hexdigest().
        let cases = [
            (
                65_535,
                "6e1bebca6a8229364a162a72ef064826c4cd7457bf54f190ef782bd9deff3e42",
            ),
            (
                65_536,
                "bf718b6f653bebc184e1479f1935b8da974d701b893afcf49e701f3e2f9f9c5a",
            ),
            (
                65_537,
                "008ffc88d3c96a9f307524eb361e47c5222a887fc45fa0c1fb8d429c5c23b430",
            ),
            (
                131_128,
                "1b2ae702aa62171b3d0b60a92fd0425442bb5d324e6e0feb23d1f984d1c505ac",
            ),
        ];
        for (size, _) in cases {
            fixture.write(&size.to_string(), &"a".repeat(size));
        }
        let snapshot = take(fixture.root()).unwrap();
        for (size, expected) in cases {
            assert_eq!(snapshot.files[&size.to_string()], expected, "{size}");
        }
    }

    #[test]
    fn reusing_a_process_id_does_not_block_the_next_snapshot() {
        let fixture = Fixture::new("snapshot_pid_reuse");
        let stale = format!(".harness/state/.snapshot.json.new-{}", std::process::id());
        fixture.write(&stale, "interrupted");
        let root = fixture.root();
        let snapshot = take(root).unwrap();
        write(root, &snapshot).unwrap();
        assert_eq!(read(root), Some(snapshot));
        assert_eq!(
            std::fs::read_to_string(root.join(stale)).unwrap(),
            "interrupted"
        );
    }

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
