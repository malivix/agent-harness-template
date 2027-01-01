//! The `ViewParts` type.

use crate::adapters::Evidence;
use crate::config::declared::Declared;
use crate::engine::answer::Reason;
use crate::engine::{ByteSource, History, Reading};
use crate::fixture::FixtureReport;
use crate::formats::Formats;
use crate::ledger::task::Task;
use crate::ledger::verdicts::Mark;
use crate::measures::Runs;

/// Everything that units can look at in a run. A fact that no due row needs is
/// `Err(Reason::UndeclaredFact)`, and one that could not be had is an error with its reason.
#[derive(Clone, Copy, Debug)]
pub struct ViewParts<'a> {
    /// The effective catalog, including project choices at the merge bases.
    pub catalog: Result<&'a crate::measures::Catalog, Reason>,
    /// The files, on all sides.
    pub reading: &'a Reading,
    /// The bytes of the files, to compare text once more.
    pub bytes: &'a dyn ByteSource,
    /// Past commits.
    pub history: Result<&'a History, Reason>,
    /// Patches supplied by an in-memory case instead of Git, oldest first.
    pub patches: Option<&'a [crate::engine::Patch]>,
    /// The commits of 12 months, at most 5,000.
    pub year: Result<&'a History, Reason>,
    /// The `fix` commits of the change without a test.
    pub fixes: Result<&'a [String], Reason>,
    /// Manifests, documents and other formats of the head.
    pub formats: Result<&'a Formats, Reason>,
    /// The same at each merge base.
    pub base_formats: Result<&'a [Formats], Reason>,
    /// What the project declares.
    pub declared: Result<&'a Declared, Reason>,
    /// The same at each merge base, to tell what is new.
    pub base_declared: Result<&'a [Declared], Reason>,
    /// The answers of adapters. Each has passed its probes and checks.
    pub evidence: &'a [Evidence],
    /// This run and past runs.
    pub runs: Result<&'a Runs, Reason>,
    /// What people and reviewers said about findings.
    pub marks: Result<&'a [Mark], Reason>,
    /// The task.
    pub task: Result<&'a Task, Reason>,
    /// How each row did on its planted fault.
    pub fixtures: Result<&'a FixtureReport, Reason>,
}
