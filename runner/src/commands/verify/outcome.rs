//! The `Outcome` type of the `verify` module, in its own file (CODE-13).

use crate::commands::Report;

/// How the run of one checkout ended.
#[derive(Debug)]
pub(super) struct Outcome {
    pub(super) report: Report,
    /// The line that names the steps without a result, from [`super::one::not_run`].
    pub(super) not_run: Option<String>,
}
