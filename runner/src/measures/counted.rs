//! The `Counted` type.

use serde::Deserialize;

/// Which findings of a row are only numbers in the table at the end of the profile.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Counted {
    /// All of them.
    Always,
    /// Those whose value is at most this one.
    UpTo(f64),
}

impl Counted {
    /// Whether one with this value is only counted. One without a number has none to excuse it.
    #[must_use]
    pub fn has(self, value: Option<f64>) -> bool {
        match self {
            Self::Always => true,
            Self::UpTo(most) => value.is_some_and(|value| value <= most),
        }
    }
}
