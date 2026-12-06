//! The `BasePlan` type of the `base` module, in its own file (CODE-13).

/// What runs from the merge base in a CI pull request run (harness.md section 15.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BasePlan {
    /// The branch build alone gates, core checks included. `reason` is the line the run
    /// prints first.
    BranchOnly {
        /// Why no merge-base run happens, as printed.
        reason: &'static str,
    },
    /// The merge-base build at `sha` runs the core `steps` first. The branch build then gates
    /// every other step and runs these as report rows.
    BaseCore {
        /// The merge-base commit.
        sha: String,
        /// The core step IDs the merge-base run gets, one `--step` each.
        steps: Vec<String>,
    },
}
