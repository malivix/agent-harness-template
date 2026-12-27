//! The `SettingText` type.

use std::fmt;

use crate::counted;

/// The value of a setting. It can be a secret, so it is never printed by accident: its debug form
/// shows only the length.
#[derive(Clone, PartialEq, Eq)]
pub struct SettingText(String);

impl SettingText {
    /// Wraps a value.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        counted::add(text.len() as u64);
        Self(text)
    }

    /// The value, to compare or to measure it. Never put it into a finding.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SettingText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SettingText({} bytes)", self.0.len())
    }
}
