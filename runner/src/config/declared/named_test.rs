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
    /// Compare evaluations of the same ordered set of tasks.
    VisibleHiddenGap {
        /// Number of tasks, including ones an evaluator did not finish.
        tasks: u32,
    },
    /// A published format and the exact synthetic file that represents it.
    UnreadableOldData {
        /// Released version, never a draft.
        release: String,
        /// Repository-relative file.
        sample: String,
        /// Lowercase SHA-256 of the released sample.
        sha256: String,
    },
    /// Expectations for `contract-violations`.
    ContractViolations {
        /// Identifier of the exact check.
        label: String,
        /// A precondition, postcondition or invariant.
        kind: String,
    },
    /// Expectations for `leaks-at-test-end`.
    LeaksAtTestEnd {
        /// Runtime observed at suite end.
        runtime: String,
        /// Identifier of the test suite.
        suite: String,
        /// Observation window after the final test.
        grace_ms: u32,
    },
    /// Expectations for `every-failure-point`.
    EveryFailurePoint {
        /// Identity of the outside call site.
        site: String,
        /// File containing this call.
        source: String,
    },
    /// Expectations for `consumer-bad-delivery`.
    ConsumerBadDelivery {
        /// Two distinct events in clean delivery order.
        events: [String; 2],
        /// Whether the order of effects is significant.
        ordered: bool,
    },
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
            Self::VisibleHiddenGap { .. } => "visible-hidden-gap",
            Self::UnreadableOldData { .. } => "unreadable-old-data",
            Self::ContractViolations { .. } => "contract-violations",
            Self::LeaksAtTestEnd { .. } => "leaks-at-test-end",
            Self::EveryFailurePoint { .. } => "every-failure-point",
            Self::ConsumerBadDelivery { .. } => "consumer-bad-delivery",
            Self::FullSmallDomain { .. } => "full-small-domain",
            Self::BoundedExhaustive { .. } => "bounded-exhaustive",
        }
    }
}
