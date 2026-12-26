//! The `Reading` type.

use std::sync::Arc;

use super::answer::Reason;
use super::facts::SourceSet;
use super::{Project, Unread, WorkCounts};

/// Everything that one run of the engine read. All rows of the run share it.
#[derive(Debug)]
pub struct Reading {
    /// The files and the change.
    pub sources: Arc<SourceSet>,
    /// The project now.
    pub head: Project,
    /// The project at each merge base, in the order of `Change::bases`. An error says why there
    /// is none, also when no due row needs one ([`Reason::UndeclaredFact`]).
    pub bases: Result<Vec<Project>, Reason>,
    /// Files that were not read, on all sides, and those that changed meanwhile.
    pub gaps: Unread,
    /// How much was done.
    pub counts: WorkCounts,
}
