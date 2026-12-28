//! Runtime state for a single built-in check.

use std::path::PathBuf;

use super::inventory_checkout::BaseCheckout;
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
}
