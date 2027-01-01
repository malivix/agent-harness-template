//! Finite option domains with a record of completed configurations.
use serde::Deserialize;
use std::collections::BTreeMap;

/// A set of options exercised together in one suite.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Combinations {
    /// Public suite label.
    pub name: String,
    /// Declaration format.
    pub version: u32,
    /// Source of the completed test records.
    pub source: String,
    /// Number of options considered at a time. Defaults to two.
    pub strength: Option<u8>,
    /// Full domains, including options missing from CI.
    pub options: BTreeMap<String, Vec<String>>,
    /// Each partial assignment removes the configurations it matches.
    #[serde(default)]
    pub exclude: Vec<BTreeMap<String, String>>,
    /// Full configurations for which the project records a completed test.
    #[serde(default)]
    pub completed: Vec<BTreeMap<String, String>>,
    /// Optional repository workflow that supplied the configurations.
    pub workflow: Option<String>,
    /// The matrix job in that workflow.
    pub job: Option<String>,
}
