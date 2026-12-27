//! The `StateTable` type.

use serde::Deserialize;

/// Which steps between states are allowed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateTable {
    /// Its name.
    pub name: String,
    /// The type in the code that holds the state.
    #[serde(rename = "type")]
    pub state_type: Option<String>,
    /// The allowed steps.
    #[serde(default)]
    pub allowed: Vec<(String, String)>,
}
