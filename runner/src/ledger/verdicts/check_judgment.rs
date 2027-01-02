//! Explicit decisions about the whole change, separate from finding marks.

use std::path::Path;

use crate::engine::answer::Reason;
use serde::Deserialize;

use super::Marker;

/// A local review of one set of files for the purpose of one check.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CheckJudgment {
    /// The repository named by the run, including in a shared workspace.
    pub repo: String,
    /// Tree examined by the check.
    pub tree: String,
    /// Exact step ID, including any unit.
    pub check: String,
    /// Source role. Only an explicit owner decision counts.
    pub by: Marker,
    /// Whether this change was already right when the check examined it.
    pub right: bool,
}

impl CheckJudgment {
    /// An owner-supplied snapshot. Never infer a decision from a partial file.
    pub(crate) fn read(root: &Path, repo: &str, bytes: u64) -> Result<Vec<Self>, Reason> {
        crate::ledger::snapshot(root, "check-judgments.jsonl", bytes, |item: &Self| {
            item.repo == repo
        })
    }
}
