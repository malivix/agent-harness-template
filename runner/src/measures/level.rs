//! The `Level` type.

use serde::Deserialize;

/// How far the word of a row counts. A row earns its level: see `measures/proof.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// It does not run.
    Off,
    /// It stands in the profile only.
    Weak,
    /// It is shown at the end of `verify`.
    Medium,
    /// It is shown, and the owner may let it stop a change.
    Strong,
}
