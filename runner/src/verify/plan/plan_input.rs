//! The `PlanInput` type of the `plan` module, in its own file (CODE-13).

use crate::checks::CheckEntry;
use crate::config::gates::GatesFile;
use std::path::{Path, PathBuf};

use super::{Baseline, CrateScope, History, Place, Selection, Tier};

/// Everything the planner reads. No field comes from the process environment.
#[derive(Clone, Copy, Debug)]
pub struct PlanInput<'a> {
    /// The checkout, for the `uses` key of a step.
    pub root: &'a Path,
    /// Compare missing step inputs with the merge base or the matching local default tip.
    /// The branch pass alone checks for lost inputs in a CI pull request.
    pub uses_base: Option<&'a str>,
    /// The tier to plan.
    pub tier: Tier,
    /// The branch's `harness/gates.toml`.
    pub branch: &'a GatesFile,
    /// What the default branch holds.
    pub baseline: Baseline<'a>,
    /// The in-process checks. Each harness check runs first.
    pub registry: &'a [CheckEntry],
    /// The `--step` IDs. Empty means every step.
    pub filter: &'a [String],
    /// The `--skip` IDs: steps left out of the run. Empty leaves none out.
    pub skip: &'a [String],
    /// Which steps of the tier the run may plan.
    pub selection: Selection,
    /// The changed paths, relative to the root.
    pub changed_files: &'a [PathBuf],
    /// The changed crates.
    pub packages: &'a [String],
    /// The changed crates with a library target.
    pub lib_packages: &'a [String],
    /// The merge-base commit, or `None`.
    pub merge_base: Option<&'a str>,
    /// Whether `None` in `merge_base` means a run on the default-branch tip.
    pub history: History,
    /// Which crates count as changed.
    pub crates: CrateScope,
    /// Where the run happens.
    pub place: Place,
}
