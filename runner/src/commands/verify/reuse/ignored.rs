//! The files that git ignores and that a step can read: installed packages, `.env`, generated code.
//!
//! Git reports no change of them, so each has a stamp of its size, kind and time of the last
//! change. Left out are the folders of the harness, linked worktrees, and caches, which a tool
//! checks itself: a folder with a `CACHEDIR.TAG`, as Cargo, pytest and Ruff write it, and the
//! names in [`CACHES`]. uv marks a virtual environment as a cache too, but its packages are inputs.

use std::collections::hash_map::DefaultHasher;
use std::ffi::OsString;
use std::fs::Metadata;
use std::hash::{Hash, Hasher as _};
use std::path::{Path, PathBuf};

use crate::git;

/// Names of caches without a tag, of files that a desktop writes, of the harness's own folder,
/// which each unit can have, and of the data of another repository.
const CACHES: &[&str] = &[
    ".DS_Store",
    ".cache",
    ".git",
    ".harness",
    ".vite",
    ".vite-temp",
    "__pycache__",
];

/// With more files than this, the walk would cost more than it saves.
pub(super) const MAX_FILES: usize = 400_000;

/// Threads for one folder. With 8, a walk over 105,000 files took 0.17 s, not 0.53 s.
const MAX_THREADS: usize = 8;

/// A folder with at least this many entries is worth more than one thread.
const MANY_ENTRIES: usize = 64;

/// Each path from the root with its stamp, always in the same order.
pub(super) type Files = Vec<(PathBuf, u64)>;

/// `None` when git cannot list the files or there are too many.
pub(super) fn read(root: &Path, scratch: &Path) -> Option<Files> {
    let own = [".artifacts", crate::workspace::WORKTREES].map(|folder| root.join(folder));
    let skipped: Vec<_> = own.into_iter().chain([scratch.to_path_buf()]).collect();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut walk = Walk {
        root,
        skipped: &skipped,
        threads: threads.min(MAX_THREADS),
        files: Vec::new(),
    };
    let mut found = git::ignored(root).ok()?;
    found.sort();
    for path in found {
        walk.visit(&root.join(path))?;
    }
    Some(walk.files)
}

pub(super) fn hash_of(value: &impl Hash) -> u64 {
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

struct Walk<'a> {
    root: &'a Path,
    skipped: &'a [PathBuf],
    threads: usize,
    files: Files,
}

impl Walk<'_> {
    fn visit(&mut self, path: &Path) -> Option<()> {
        let is_cache = |name| CACHES.iter().any(|cache| *cache == name);
        let is_own = self.skipped.iter().any(|skip| path.starts_with(skip));
        if is_own || path.file_name().is_some_and(is_cache) {
            return Some(());
        }
        if self.files.len() >= MAX_FILES {
            return None;
        }
        // A file that this run cannot look at, no step of it can read.
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return Some(());
        };
        let short = path.strip_prefix(self.root).unwrap_or(path).to_path_buf();
        if !meta.is_dir() {
            let stamp = hash_of(&(meta.len(), meta.is_symlink(), last_change(&meta)?));
            self.files.push((short, stamp));
            return Some(());
        }
        let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
        let mut names: Vec<_> = entries.map(|entry| entry.file_name()).collect();
        let has = |name: &str| names.iter().any(|entry| entry == name);
        let is_worktree = has(".jj") || (has(".git") && path.join(".git").is_file());
        if is_worktree || (has("CACHEDIR.TAG") && !has("pyvenv.cfg")) {
            return Some(());
        }
        self.files.push((short, 0));
        names.sort();
        if self.threads > 1 && names.len() >= MANY_ENTRIES {
            return self.visit_parts(path, &names);
        }
        names
            .iter()
            .try_for_each(|name| self.visit(&path.join(name)))
    }

    /// Gives each thread an equal part of the entries of `folder`.
    fn visit_parts(&mut self, folder: &Path, names: &[OsString]) -> Option<()> {
        let (root, skipped) = (self.root, self.skipped);
        let visit = |part: &[OsString]| {
            let mut walk = Walk {
                root,
                skipped,
                threads: 1,
                files: Vec::new(),
            };
            let done = part
                .iter()
                .try_for_each(|name| walk.visit(&folder.join(name)));
            done.map(|()| walk.files)
        };
        let size = names.len().div_ceil(self.threads);
        let parts: Vec<Files> = std::thread::scope(|scope| {
            let running: Vec<_> = names
                .chunks(size)
                .map(|part| scope.spawn(move || visit(part)))
                .collect();
            let ended = running.into_iter().map(|thread| thread.join().ok()?);
            ended.collect::<Option<_>>()
        })?;
        self.files.extend(parts.into_iter().flatten());
        (self.files.len() <= MAX_FILES).then_some(())
    }
}

/// On Unix the time of the last change of any kind, which no program can set.
#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "other systems can have no time")]
fn last_change(meta: &Metadata) -> Option<(i64, i64)> {
    use std::os::unix::fs::MetadataExt as _;
    Some((meta.ctime(), meta.ctime_nsec()))
}

#[cfg(not(unix))]
fn last_change(meta: &Metadata) -> Option<std::time::SystemTime> {
    meta.modified().ok()
}
