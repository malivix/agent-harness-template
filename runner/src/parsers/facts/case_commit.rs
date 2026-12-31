//! The `CaseCommit` type.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::engine::facts::{ChangeStatus, ObjectId};
use crate::engine::{CommitFacts, CommitKind, FileChange};
use crate::git::Commit;

/// Commits of a made project that are all the same.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseCommit {
    /// How many.
    #[serde(default = "one")]
    pub times: usize,
    /// The first line of the message.
    #[serde(default)]
    pub title: String,
    /// Who made it.
    #[serde(default)]
    pub author: String,
    /// The changed files, each with the added and the removed lines.
    #[serde(default)]
    pub files: BTreeMap<PathBuf, (u32, u32)>,
}

fn one() -> usize {
    1
}

/// The ID of the commit that has `after` commits after it. The merge base of a case is 0.
pub(super) fn id(after: usize) -> String {
    format!("{after:040x}")
}

/// `commits`, oldest first, one for one.
fn each(commits: &[CaseCommit]) -> impl Iterator<Item = &CaseCommit> {
    let each = commits.iter();
    each.flat_map(|commit| std::iter::repeat_n(commit, commit.times))
}

/// The commits as `git log` gives them, oldest first. The newest one has the ID `last`.
pub(super) fn messages(commits: &[CaseCommit], last: usize) -> Vec<Commit> {
    let count = each(commits).count();
    let commits = each(commits).zip((last..last + count).rev());
    let commits = commits.map(|(commit, at)| Commit {
        sha: id(at),
        parents: vec![id(at + 1)],
        message: commit.title.clone(),
        files: commit.files.keys().cloned().collect(),
        updated: None,
    });
    commits.collect()
}

/// The facts of the commits, newest first, each on the one before. A file is new where it stands for
/// the first time.
pub(super) fn facts(commits: &[CaseCommit], last: usize) -> Vec<CommitFacts> {
    let mut seen: BTreeSet<&Path> = BTreeSet::new();
    let count = each(commits).count();
    let commits = each(commits).zip((last..last + count).rev());
    let commits = commits.filter_map(|(commit, at)| {
        let files = commit.files.iter().map(|(path, lines)| FileChange {
            status: if seen.insert(path) {
                ChangeStatus::Added
            } else {
                ChangeStatus::Modified
            },
            lines: Some(*lines),
            path: path.clone(),
            old_path: None,
        });
        let files = files.collect();
        let mut author = [0; 8];
        author.copy_from_slice(&crate::sha256::digest(commit.author.as_bytes())[..8]);
        Some(CommitFacts {
            id: ObjectId::parse(&id(at))?,
            parents: vec![ObjectId::parse(&id(at + 1))?],
            time: 0,
            author,
            kind: CommitKind::Other,
            reverts: None,
            files,
        })
    });
    let mut facts: Vec<CommitFacts> = commits.collect();
    facts.reverse();
    facts
}
