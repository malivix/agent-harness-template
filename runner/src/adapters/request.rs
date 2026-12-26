//! The `Request` type.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{ChangedLines, RequestProbe};

/// What the runner asks an adapter. The path of the JSON file is in `HARNESS_REQUEST`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The version of this form: 1.
    pub format: u32,
    /// A random name. The answer repeats it.
    #[serde(rename = "request")]
    pub id: String,
    /// The adapter.
    pub adapter: String,
    /// The Git tree of the files that are asked about.
    pub tree: String,
    /// The merge bases.
    pub bases: Vec<String>,
    /// The changed files.
    pub changed: Vec<ChangedLines>,
    /// The rows that need an answer.
    pub rows: Vec<String>,
    /// For each row the items that the engine knows. The adapter answers for each one.
    pub items: BTreeMap<String, Vec<String>>,
    /// Two folders for each row: one with a fault and one with a look-alike.
    pub probes: Vec<RequestProbe>,
    /// Where random numbers start.
    pub seed: u64,
    /// The seconds after which the adapter is stopped.
    pub deadline_s: u64,
    /// The folder where it may write.
    pub folder: String,
    /// The label for everything that it starts.
    pub label: String,
}
