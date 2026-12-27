//! The `ChangedLines` type.

use serde::{Deserialize, Serialize};

/// A changed file in a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangedLines {
    /// Its path.
    pub path: String,
    /// The path at the merge base, when that was another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_path: Option<String>,
    /// The first and the last line of each changed part.
    pub lines: Vec<(u32, u32)>,
}
