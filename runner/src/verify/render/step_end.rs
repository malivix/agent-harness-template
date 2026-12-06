//! The `StepEnd` type of the `render` module, in its own file (CODE-13).

use crate::config::gates::Step;
use crate::config::quality::QualityFile;
use std::path::Path;
use std::time::Duration;

use super::Ending;

/// What [`step_row`](super::step_row) reads for one step.
#[derive(Clone, Copy, Debug)]
pub struct StepEnd<'a> {
    /// The step.
    pub step: &'a Step,
    /// How it ended.
    pub ending: &'a Ending,
    /// Its wall time.
    pub wall: Duration,
    /// The QM rows, for the stage of each finding.
    pub quality: &'a QualityFile,
    /// The step's log file.
    pub log: &'a Path,
    /// The last lines of the log.
    pub tail: &'a [String],
}
