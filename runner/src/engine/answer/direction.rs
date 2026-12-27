//! The `Direction` type.

use serde::Deserialize;

/// The side on which a value is bad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// More is worse.
    Above,
    /// Less is worse.
    Below,
}
