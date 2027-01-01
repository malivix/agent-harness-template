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
    /// What property the writers must preserve.
    pub kind: Option<String>,
    /// How writers coordinate, or an explicit absence of coordination.
    pub guard: Option<String>,
    /// Local name of the declared constraint, lock or writer.
    pub evidence: Option<String>,
}
