//! The `PersonalData` type.

use serde::Deserialize;

/// A field with personal data.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalData {
    /// The field, such as `users.email`.
    pub field: String,
    /// Why it is kept.
    pub purpose: String,
    /// How long it may be kept.
    pub keep_days: Option<u32>,
    /// Where it comes in.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Where it may go.
    #[serde(default)]
    pub sinks: Vec<String>,
}
