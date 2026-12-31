//! The registry of in-process checks and the types every check and parser shares.
//!
//! A check never prints. It returns a [`CheckOutput`], and `verify` or `check-harness` renders
//! it. A problem prints as `path:line: check-id: message; fix`.

use std::path::{Path, PathBuf};

use crate::config::project::Project;
use crate::exit::HarnessError;

pub mod agents_md;
pub(crate) mod change_view;
pub mod commits;
pub(crate) mod doc_text;
pub mod duplicates;
pub mod generated_drift;
pub(crate) mod inventory_checkout;
pub mod links;
pub mod measures;
pub mod members;
pub mod mutants;
pub mod protected_diff;
pub mod secrets;
pub mod test_integrity;
pub mod test_lists;
#[cfg(test)]
pub(crate) mod test_support;
pub mod unsafe_scope;

mod approval;
pub use approval::Approval;

mod check_output;
pub use check_output::CheckOutput;

mod check_run;
pub use check_run::CheckRun;

mod check_entry;
pub use check_entry::CheckEntry;

mod program_output;
pub use program_output::ProgramOutput;

mod project_facts;
pub use project_facts::ProjectFacts;

mod reading_cell;
pub use reading_cell::ReadingCell;

mod shared_reading;
pub use shared_reading::SharedReading;

mod parse_context;

mod past_runs;
pub use parse_context::{ParseContext, Question};

/// What a check reads.
#[derive(Clone, Copy, Debug)]
pub struct CheckContext<'a> {
    /// The checkout the check reads.
    pub root: &'a Path,
    /// The merge-base commit SHA, or `None` on the first commit or with no default branch.
    pub merge_base: Option<&'a str>,
    /// True when the changed files are the staged files only.
    pub staged: bool,
    /// True when the run is the CI run.
    pub ci: bool,
    /// The changed paths, relative to `root`.
    pub changed_files: &'a [PathBuf],
    /// The changed crates, or every crate with `--all-crates`.
    pub packages: &'a [String],
    /// The GitHub reviews, code owners and head of a CI pull request run. `None` elsewhere,
    /// and then no finding passes on an owner's approval.
    pub approval: Option<&'a Approval>,
    /// Where the run happens. `ci` alone cannot tell a pull request run, whose unapproved
    /// protected and core changes land on the CI rows, from a push or schedule run.
    pub place: crate::verify::plan::Place,
    /// The checkout's own `harness/project.toml` (or its defaults).
    pub project: &'a Project,
    /// The copy of `harness/project.toml` whose trust-bearing keys judge the change: the
    /// merge base's copy, as [`Project::load_trusted`] picks it. The core checks read it.
    pub policy: &'a Project,
    /// What the measure engine read. The first check that needs it fills it, and the whole run
    /// shares it. `None` where a check runs alone and the engine is not wanted.
    pub reading: Option<&'a ReadingCell>,
}

/// An in-process check.
pub type CheckFn = fn(&CheckContext<'_>, &mut CheckRun) -> Result<CheckOutput, HarnessError>;

/// Only an explicit verify step can publish outside data.
pub(crate) const FETCH_LISTS: &str = "fetch-lists";

/// Every in-process check. Each check task adds its row.
pub const CHECKS: &[CheckEntry] = &[
    CheckEntry {
        id: "unsafe-scope",
        run: |ctx, _| unsafe_scope::run(ctx),
        harness: false,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "test-integrity",
        run: |ctx, _| test_integrity::run(ctx),
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "commits",
        run: |ctx, _| commits::run(ctx),
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "agents-md",
        run: |ctx, _| agents_md::run(ctx),
        harness: true,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "links",
        run: |ctx, _| links::run(ctx),
        harness: true,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "generated-drift",
        run: |ctx, _| generated_drift::run(ctx),
        harness: true,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "secrets",
        run: |ctx, _| secrets::run(ctx),
        harness: false,
        needs_merge_base: false,
    },
    CheckEntry {
        id: "duplicates",
        run: |ctx, _| duplicates::run(ctx),
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "test-lists",
        run: test_lists::run,
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "protected-diff",
        run: |ctx, _| protected_diff::run(ctx),
        harness: false,
        needs_merge_base: true,
    },
    CheckEntry {
        id: "measures",
        run: |ctx, _| measures::run(ctx),
        harness: false,
        needs_merge_base: false,
    },
    CheckEntry {
        id: FETCH_LISTS,
        run: crate::adapters::fetch_lists,
        harness: false,
        needs_merge_base: false,
    },
    CheckEntry {
        id: mutants::ID,
        run: mutants::run,
        harness: false,
        needs_merge_base: false,
    },
];

/// Builds a step record from a program's output (HAR-11).
pub type ParserFn = fn(&ProgramOutput, &ParseContext<'_>) -> Result<CheckOutput, HarnessError>;

/// The entry of `registry` with the ID `id`, else the retired check of that ID.
#[must_use]
pub fn find<'a>(registry: &'a [CheckEntry], id: &str) -> Option<&'a CheckEntry> {
    registry
        .iter()
        .find(|entry| entry.id == id)
        .or_else(|| crate::retired::check(id))
}
