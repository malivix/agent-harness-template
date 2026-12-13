//! Runtime state for a single built-in check.

use super::Phases;
use crate::verify::run_step::Deadline;

/// A fresh recorder and, when configured, one deadline shared by all phases.
#[derive(Debug, Default)]
pub struct CheckRun {
    pub(crate) phases: Phases,
    pub(crate) deadline: Option<Deadline>,
}
