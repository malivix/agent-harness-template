//! The `FailedTest` type.

use serde::{Deserialize, Serialize};

/// A test that failed once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedTest {
    /// Its ID.
    pub test: String,
    /// The kind of the failure, such as `assertion`, `timeout` or `crash`.
    pub kind: String,
    /// The SHA-256 of the text of the failure without numbers and paths.
    pub text_hash: String,
    /// The commit.
    pub commit: String,
    /// The Unix time.
    pub at: i64,
}
