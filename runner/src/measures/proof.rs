//! The `Proof` type.

use serde::Deserialize;

use super::Level;

/// What an experiment has shown for a row: an entry of `measures/proof.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    /// The level that it allows.
    pub level: Level,
    /// The experiment.
    pub experiment: String,
    /// The counts, such as `30 of 30 found, 0 of 60 false`.
    pub shown: String,
    /// The date.
    pub date: String,
}
