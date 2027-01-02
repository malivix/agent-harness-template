//! An explicitly supplied sample of local step reuse and its fresh controls.
use serde::Deserialize;

/// One pass through a disposable project. Each expanded step appears once.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CacheProbe {
    /// The repository within the shared ledger.
    pub repo: String,
    /// Sampling seed chosen before collecting results.
    pub seed: u64,
    /// Unique source run.
    pub group: String,
    /// Exact tree checked.
    pub tree: String,
    /// Identity of the inputs at the start of the probe.
    pub inputs: String,
    /// Identity of the toolchain.
    pub tool: String,
    /// Expanded step names and reuse flags from timing.
    pub steps: Vec<(String, bool)>,
    /// Independent attempts on the selected step.
    pub fresh: Vec<FreshCheck>,
}

/// A rerun of one selected step.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FreshCheck {
    /// Distinct execution identifier.
    pub attempt: String,
    /// Tree examined.
    pub tree: String,
    /// Input identity.
    pub inputs: String,
    /// Toolchain identity.
    pub tool: String,
    /// Expanded step name.
    pub step: String,
    /// Only completed passes and failures can settle a comparison.
    pub result: String,
    /// Another cache hit is not a probe.
    pub reused: bool,
}
