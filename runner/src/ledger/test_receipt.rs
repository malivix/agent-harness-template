//! A single named test result, separate from a whole suite's exit status.
use serde::Deserialize;

/// A completed named case supplied by the project's test recorder.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestReceipt {
    /// Repository in a possibly shared ledger.
    pub repo: String,
    /// Tree examined by the test.
    pub tree: String,
    /// Exact step ID including the unit.
    pub step: String,
    /// Digest of the test identity.
    pub test: String,
    /// Only a named pass or failure can support a change of outcome.
    pub result: String,
}
