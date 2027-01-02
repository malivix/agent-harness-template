//! Identity of one execution and the named tests that failed in it.

use serde::{Deserialize, Serialize};

/// Failure identities for comparing completed full checks of the same files.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TestFailures {
    /// An execution counts once even if its ledger line was repeated.
    pub attempt: String,
    /// Step ID and digest of the parsed test name, without the failure text.
    pub tests: Vec<(String, String)>,
}
