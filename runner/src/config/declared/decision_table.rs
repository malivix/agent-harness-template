//! The `DecisionTable` type.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Value;

/// Which answer belongs to which case.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionTable {
    /// Its name.
    pub name: String,
    /// The values of each condition.
    pub columns: BTreeMap<String, Vec<Value>>,
    /// The cases. `*` fits every value, and `then` is the answer.
    #[serde(default)]
    pub rows: Vec<BTreeMap<String, Value>>,
}
