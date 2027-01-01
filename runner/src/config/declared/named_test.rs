//! A test identity and its predeclared comparison.
use serde::Deserialize;

/// Name and pin the producer before collecting its observations.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedTest {
    /// Distinct within a comparison.
    pub name: String,
    /// Stable identifier of the operation under test.
    pub test: String,
    /// Test driver.
    pub producer: String,
    /// Exact driver version.
    pub version: String,
    /// Which observations are required.
    pub check: TestCheck,
}

/// Expectations recorded before testing the change.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(tag = "row", rename_all = "kebab-case", deny_unknown_fields)]
pub enum TestCheck {
    /// Enumerate a Cartesian product in declaration order.
    FullSmallDomain {
        /// The function is deterministic and free of side effects.
        pure: bool,
        /// Finite argument types, last one varies fastest.
        arguments: Vec<String>,
        /// Zero-based ordinal positions with an intentional difference.
        #[serde(default)]
        allowed: Vec<usize>,
    },
    /// Compare complete sweeps in order of increasing size.
    BoundedExhaustive {
        /// Number of candidate structures per size before validity and symmetry cuts.
        candidates: Vec<usize>,
    },
}
impl TestCheck {
    pub(crate) fn row(&self) -> &'static str {
        match self {
            Self::FullSmallDomain { .. } => "full-small-domain",
            Self::BoundedExhaustive { .. } => "bounded-exhaustive",
        }
    }
}
