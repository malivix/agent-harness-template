//! The `RunWhen` type.

use serde::Deserialize;

/// The run in which a row is due. Each one also has the rows of the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunWhen {
    /// Each `verify`.
    Verify,
    /// The run on a pull request.
    Ci,
    /// The scheduled run.
    Schedule,
}
