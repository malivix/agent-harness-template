//! The `Finding` type of the `record` module, in its own file (CODE-13).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One problem a step found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// The compiler says the check treats this warning as an error.
    #[serde(skip)]
    pub promoted_warning: bool,
    /// Digest of a parsed test identity, independent of the diagnostic text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_id: Option<String>,
    /// The measure the finding counts against, such as `QM-31`.
    pub qm: String,
    /// The file of the problem, relative to the checkout root.
    pub path: Option<PathBuf>,
    /// The 1-based line of the problem.
    pub line: Option<u32>,
    /// The first and last column of the marked text on this line, both inclusive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<(u32, u32)>,
    /// The measured value, when the measure has one.
    pub value: Option<String>,
    /// The limit the value broke.
    pub limit: Option<String>,
    /// What is wrong.
    pub message: String,
    /// The fix line.
    pub fix: String,
}
