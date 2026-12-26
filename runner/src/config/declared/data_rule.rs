//! The `DataRule` type.

use serde::Deserialize;

/// A query that must find nothing.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataRule {
    /// What must hold.
    pub name: String,
    /// The database.
    pub store: String,
    /// The query. Each row that it gives breaks the rule.
    pub query: String,
}
