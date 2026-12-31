//! Ordered local SQL inputs. No connection or database credentials.

use std::collections::BTreeSet;

use serde::Deserialize;

use super::BuildInput;

/// A pre-existing exemption from checking index coverage on a small table.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SmallTable {
    /// Declared database name.
    pub database: String,
    /// Relation with schema if qualified.
    pub table: String,
}

/// One history of schema changes in a project.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Database {
    /// Stable project identifier.
    pub name: String,
    /// SQL dialect of this history.
    pub dialect: String,
    /// Database major version for version-dependent checks.
    pub version: Option<u16>,
    /// Project-relative directory of numbered SQL migrations.
    pub migrations: String,
}

impl Database {
    pub(super) fn valid(entries: &[Self]) -> bool {
        let mut names = BTreeSet::new();
        let mut paths = BTreeSet::new();
        entries.iter().all(|db| {
            BuildInput::valid_step(&db.name)
                && names.insert(&db.name)
                && BuildInput::path(&db.migrations)
                && paths.insert(&db.migrations)
                && BuildInput::valid_step(&db.dialect)
                && db.version != Some(0)
        })
    }
}
