//! The counts and stable labels of a completed test.
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContractSample {
    pub enabled: bool,
    pub reached: usize,
    pub violations: usize,
    pub assertions: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndSample {
    pub tests: usize,
    pub live: Vec<String>,
    pub finished: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FailureSample {
    pub once: String,
    pub onward: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Terminal {
    pub state: String,
    pub effects: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeliverySample {
    pub clean: Terminal,
    pub duplicate: Terminal,
    pub swapped: Terminal,
    pub replay: Terminal,
    pub poison: Terminal,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Decoding {
    Read,
    Failed,
    Missing,
}
