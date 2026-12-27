//! The `Marker` type.

use serde::{Deserialize, Serialize};

/// Who marked a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Marker {
    /// The owner of the project.
    Owner,
    /// Someone who did not write the change.
    Reviewer,
    /// Who wrote the change. This mark never moves a level.
    Author,
}
