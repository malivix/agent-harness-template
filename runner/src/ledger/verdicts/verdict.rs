//! The `Verdict` type.

use serde::{Deserialize, Serialize};

/// What a finding was worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// It led to a better change.
    Useful,
    /// It is true and nobody needs it.
    Useless,
    /// It is false.
    Wrong,
}
