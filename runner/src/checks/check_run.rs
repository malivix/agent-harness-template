//! Runtime state for a single built-in check.

use std::path::PathBuf;

use super::inventory_checkout::BaseCheckout;
use crate::mutants::{Tries, Words};
use crate::verify::run_step::Deadline;

/// What verify gives a check and what the check tells it, apart from the findings.
#[derive(Debug, Default)]
pub struct CheckRun {
    /// Main checkout resolved by verify. Standalone checks resolve it on demand.
    pub(crate) tools_root: Option<PathBuf>,
    /// Why the check cannot pass even if some units returned results.
    pub(crate) incomplete: Option<&'static str>,
    pub(crate) deadline: Option<Deadline>,
    /// A checkout of the merge base for `test-lists`, made while the step waited.
    pub(crate) checkout: Option<BaseCheckout>,
    /// The folder of the run.
    pub(crate) run_dir: Option<PathBuf>,
    /// What the check `mutants` tries.
    pub(crate) tries: Tries,
    /// What the check `mutants` says. Its survivors are no findings: they fail nothing.
    pub(crate) told: Option<Words>,
}
