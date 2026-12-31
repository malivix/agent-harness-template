//! How to identify codes and where to find their public descriptions.
use serde::Deserialize;

/// Whole error identifiers and their public TOML table.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorCodes {
    /// A regular expression matching the whole code.
    pub pattern: String,
    /// Repository path to a flat TOML table of strings.
    pub file: String,
}
