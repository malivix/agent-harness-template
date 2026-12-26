//! The past commits of a project.

mod commit_facts;
mod commit_kind;
mod commit_lines;
mod file_change;
mod file_lines;
mod history_scope;

pub use commit_facts::CommitFacts;
pub use commit_kind::CommitKind;
pub use commit_lines::CommitLines;
pub use file_change::FileChange;
pub use file_lines::FileLines;
pub use history_scope::HistoryScope;

use super::Work;
use super::answer::{Origin, Reason};
use super::facts::SourceSet;
use crate::store::Store;

/// Commits with their files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    /// The commits, newest first.
    pub commits: Vec<CommitFacts>,
    /// The Unix time of the oldest one.
    pub reaches_back_to: i64,
    /// All of the scope is here. False in a shallow clone.
    pub complete: bool,
    /// Whether some came from the store.
    pub origin: Origin,
}

/// Reads the commits of `scope`. With [`HistoryScope::ThisChange`] it never opens the store, so a
/// gate cannot rest on a stored row.
///
/// # Errors
///
/// [`Reason::ShallowHistory`], [`Reason::PartialClone`], [`Reason::NoMergeBase`],
/// [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn history(
    _sources: &SourceSet,
    _scope: HistoryScope,
    _store: &Store,
    _work: &Work,
) -> Result<History, Reason> {
    Err(Reason::NotBuilt)
}

/// The changed lines of commits of `history`, in the same order. They cost more than the commits,
/// so only a row that compares lines asks for them.
///
/// # Errors
///
/// As [`history`].
pub fn commit_lines(
    _sources: &SourceSet,
    _history: &History,
    _store: &Store,
    _work: &Work,
) -> Result<Vec<CommitLines>, Reason> {
    Err(Reason::NotBuilt)
}
