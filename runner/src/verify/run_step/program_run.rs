//! The `ProgramRun` type of the `run_step` module, in its own file (CODE-13).

use crate::checks::ProgramOutput;
use std::time::Duration;

/// How a program step ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramRun {
    /// The exit status and the two output streams, read back from their files.
    pub output: ProgramOutput,
    /// True when the step reached its timeout, even if cleanup failed.
    pub timed_out: bool,
    /// The wall time from start to end.
    pub wall: Duration,
    /// Why the runner could not run the step or keep its log, when it could not. A step with
    /// a fault never reaches its parser.
    pub fault: Option<String>,
}
