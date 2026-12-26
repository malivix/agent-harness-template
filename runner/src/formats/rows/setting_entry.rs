//! The `SettingEntry` type.

use super::SettingText;

/// A name with its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingEntry {
    /// The name, with a dot between its parts.
    pub name: String,
    /// The value.
    pub value: SettingText,
    /// Its line.
    pub line: u32,
}
