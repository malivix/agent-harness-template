//! The `Direction` type of the `quality` module, in its own file (CODE-13).

use serde::Deserialize;

/// Which way a value gets better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// A higher value is better.
    Up,
    /// A lower value is better.
    Down,
}
