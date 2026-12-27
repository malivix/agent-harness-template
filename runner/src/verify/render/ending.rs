//! The `Ending` type of the `render` module, in its own file (CODE-13).

use crate::checks::CheckOutput;
use crate::parsers::evidence::TestsSeen;
use std::time::Duration;

/// How a step that was planned to run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    /// An in-process check returned.
    Checked(CheckOutput),
    /// A program exited, and its parser read the output.
    Exited {
        /// The exit status, or `None` when a signal ended it.
        status: Option<i32>,
        /// The signal that ended it.
        signal: Option<i32>,
        /// The parser's record, or why the output did not parse.
        parsed: Result<CheckOutput, String>,
    },
    /// The tier ran out of time before the step could start.
    DeadlineBeforeStart {
        /// The time limit of the tier.
        limit: Duration,
    },
    /// A step that started exceeded its time limit.
    TimedOut {
        /// The limit it passed.
        limit: Duration,
        /// What its output says about tests, as far as it came.
        seen: Box<TestsSeen>,
    },
    /// The runner could not start the step or keep its log.
    Fault(String),
}
