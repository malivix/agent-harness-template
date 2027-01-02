use serde::Deserialize;

/// One table whose functional dependencies or possible duplicate facts
/// the project is able to describe without sharing any data.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ColumnRule {
    /// Database name in the migration history.
    pub database: String,
    /// Table, with its schema when specified.
    pub table: String,
    /// Whether all functional dependencies have been supplied.
    #[serde(default)]
    pub complete: bool,
    /// Decisions that may depend on less than a key.
    #[serde(default)]
    pub dependencies: Vec<Determines>,
    /// Specific fields to compare during review.
    #[serde(default)]
    pub compare: Vec<ColumnPair>,
}

/// A set of fields fixes the value of one other field in the same row.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Determines {
    /// The fields that together determine the result.
    pub by: Vec<String>,
    /// The dependent field.
    pub field: String,
}

/// A possible second copy of a fact in the same database.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ColumnPair {
    /// Field of this table.
    pub field: String,
    /// Other column qualified by table.
    pub other: String,
}
