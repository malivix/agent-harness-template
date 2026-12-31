//! The `CriticalFunction` type.

use serde::Deserialize;

/// A project function identified by its source file and name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CriticalFunction {
    /// Its file.
    pub path: String,
    /// Its name.
    pub function: String,
}
