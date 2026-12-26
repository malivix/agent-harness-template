//! The `Evidence` type.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{EvidenceFact, LeftOut, Request};
use crate::engine::answer::Reason;

/// The answer of an adapter. Every field is needed, so an answer that was cut is none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The version of this form: 1.
    pub format: u32,
    /// The name of the request.
    pub request: String,
    /// The SHA-256 of the file of the request.
    pub request_hash: String,
    /// The adapter.
    pub adapter: String,
    /// The tool behind it.
    pub tool: String,
    /// Its version.
    pub tool_version: String,
    /// The Git tree of the files that the adapter saw.
    pub tree: String,
    /// For each row the items that it looked at. One item can belong to several rows, and a tool
    /// can fail for one of them only.
    pub done: BTreeMap<String, Vec<String>>,
    /// For each row the items that the engine did not know.
    pub more_items: BTreeMap<String, Vec<String>>,
    /// Items that it did not look at.
    pub left_out: Vec<LeftOut>,
    /// What it saw.
    pub facts: Vec<EvidenceFact>,
    /// What it saw in each probe, by its name.
    pub probe_facts: BTreeMap<String, Vec<EvidenceFact>>,
    /// It came to its end.
    pub complete: bool,
}

/// Reads the answer at `path` and checks that it belongs to `request`, whose file has the SHA-256
/// `request_hash`. Probes are judged by [`failed_rows`](super::failed_rows).
///
/// # Errors
///
/// [`Reason::ReportCut`], [`Reason::OtherTree`], [`Reason::NotReported`] for an answer to another
/// request, or [`Reason::NotBuilt`].
pub fn read_evidence(
    _path: &Path,
    _request: &Request,
    _request_hash: &str,
) -> Result<Evidence, Reason> {
    Err(Reason::NotBuilt)
}
