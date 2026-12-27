//! The `MeasureSettings` type.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::RowSetting;

/// The changes of a project, by row.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct MeasureSettings {
    /// The rows.
    pub rows: BTreeMap<String, RowSetting>,
}
