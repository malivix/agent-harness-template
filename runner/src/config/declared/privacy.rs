//! A project records its additive accounting assumptions, never underlying data.
use serde::Deserialize;

/// One population with a single release history.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrivacyLedger {
    /// Public population label.
    pub name: String,
    /// Declaration format.
    pub version: u32,
    /// Source of the accounting assumptions.
    pub source: String,
    /// Supported composition rule.
    pub accounting: String,
    /// Expected length of the history.
    pub release_count: u32,
    /// Decimal upper bound on epsilon.
    pub epsilon_budget: String,
    /// Decimal upper bound on delta.
    pub delta_budget: String,
    /// The full history.
    #[serde(default, rename = "release")]
    pub releases: Vec<PrivacyRelease>,
}

/// One charge, recorded in exact decimal units.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrivacyRelease {
    /// Sequence number starting at one.
    pub number: u32,
    /// Stable identifier in this population.
    pub id: String,
    /// Declared epsilon cost.
    pub epsilon: String,
    /// Declared delta cost.
    pub delta: String,
}
