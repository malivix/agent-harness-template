//! The `Mark` type.

use serde::{Deserialize, Serialize};

use super::{FindingKey, Marker, Verdict};

/// What someone said about one finding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The row. A row that a later catalog does not have is ignored.
    pub row: String,
    /// The finding.
    pub key: FindingKey,
    /// The Git tree that was reviewed.
    pub tree: String,
    /// Who.
    pub by: Marker,
    /// What.
    #[serde(rename = "mark")]
    pub verdict: Verdict,
    /// The session of the agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The Unix time.
    pub at: i64,
}
