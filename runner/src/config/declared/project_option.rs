//! The `ProjectOption` type.

use serde::Deserialize;

/// A setting with a few values, or a flag.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectOption {
    /// Its name.
    pub name: String,
    /// Its values.
    #[serde(default)]
    pub values: Vec<String>,
    /// An enduring switch with no planned removal.
    #[serde(default)]
    pub permanent: bool,
    /// Who removes it.
    pub owner: Option<String>,
    /// The date on which it ends, `YYYY-MM-DD`.
    pub until: Option<String>,
}
