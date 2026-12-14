//! Runtime state for a single built-in check.

use std::path::{Path, PathBuf};

use super::{Phases, phases::Phase};
use crate::exit::HarnessError;
use crate::verify::run_step::Deadline;

/// A fresh recorder and, when configured, one deadline shared by all phases.
#[derive(Debug, Default)]
pub struct CheckRun {
    pub(crate) phases: Phases,
    /// Main checkout resolved by verify. Standalone checks resolve it on demand.
    pub(crate) tools_root: Option<PathBuf>,
    /// Why the check cannot pass even if some units returned results.
    pub(crate) incomplete: Option<&'static str>,
    pub(crate) deadline: Option<Deadline>,
}

impl CheckRun {
    /// An expired phase never starts and has no timing. Always run cleanup.
    pub(crate) fn measure<T>(
        &mut self,
        phase: Phase,
        work: impl FnOnce(Option<Deadline>, Option<&Path>) -> Result<T, HarnessError>,
    ) -> Result<T, HarnessError> {
        if phase != Phase::BaseCleanup
            && let Some(deadline) = self.deadline
        {
            deadline.check()?;
        }
        self.phases
            .measure(phase, || work(self.deadline, self.tools_root.as_deref()))
    }
}
