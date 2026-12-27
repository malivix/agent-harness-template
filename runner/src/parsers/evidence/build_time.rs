//! The `BuildTime` type of the `evidence` module, in its own file (CODE-13).

use std::time::Duration;

/// How long Cargo compiled before the tests, over all builds of the output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildTime {
    /// The output has no build.
    #[default]
    None,
    /// The last build had not ended.
    Open,
    /// All builds ended.
    Took(Duration),
}
