//! The `Layers` type.

use serde::Deserialize;

/// The allowed direction between parts of the project.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layers {
    /// Path patterns, one list for each layer. A layer may use only those below it.
    #[serde(default)]
    pub order: Vec<Vec<String>>,
}
