//! The `Verdict` type of the `plan` module, in its own file (CODE-13).

use crate::message::Unmet;

/// What the planner decided for one step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The step runs.
    Run,
    /// A skip rule decided that the step has no inputs. The text is the reason.
    Skip(String),
    /// The change took away what the step needs, so it cannot run. The text names the missing inputs.
    Lost(String),
    /// The step cannot start, and only reports. The text says why.
    Broken(String),
    /// The tool of the step is missing, so only this step does not run.
    Missing(Unmet),
    /// The step has `defer_to_ci = true` and the run is local.
    Defer,
    /// The local caller confirmed CI cannot run a deferred check.
    CiUnavailable,
    /// The branch removed this default-branch step. It does not run; the run prints only its
    /// `GATE-DIFF` row.
    Removed,
}
