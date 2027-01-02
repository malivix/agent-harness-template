//! Explicit decisions about the whole change, separate from finding marks.

use std::io::Read as _;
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
        let path = root
            .join(crate::ledger::FOLDER)
            .join("check-judgments.jsonl");
        match path.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Ok(info) if info.is_file() => (),
            _ => return Err(Reason::Unreadable),
        }
        let file = std::fs::File::open(path).map_err(|_io| Reason::Unreadable)?;
        let mut data = Vec::new();
        let size = file
            .take(bytes.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|_io| Reason::Unreadable)?;
        if size as u64 > bytes {
            return Err(Reason::TooLarge);
        }
        let mut all = Vec::new();
        for line in data
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            let item: Self = serde_json::from_slice(line).map_err(|_json| Reason::PartUnread)?;
            if item.repo == repo {
                all.push(item);
            }
        }
        Ok(all)
    }
}
