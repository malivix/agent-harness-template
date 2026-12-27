//! The `RowSetting` type.

use serde::Deserialize;

use crate::measures::{Level, Limit, RunWhen};

/// What a project changes for one row. What is left out stays as the catalog says.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowSetting {
    /// Another level, not above the one of the catalog.
    pub level: Option<Level>,
    /// Another limit.
    pub limit: Option<Limit>,
    /// Another run.
    pub run: Option<RunWhen>,
}
