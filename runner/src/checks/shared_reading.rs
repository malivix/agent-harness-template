//! The `SharedReading` type.

use crate::engine::answer::Reason;
use crate::engine::{Checkout, Reading};
use crate::formats::Formats;

/// All that the engine read in a run, as the checks and the units share it.
#[derive(Debug)]
pub struct SharedReading {
    /// The source files of all sides, joined.
    pub reading: Reading,
    /// The bytes behind them. A unit that prints a line of source reads it here.
    pub bytes: Checkout,
    /// Manifests, documents and the like at the head.
    pub formats: Formats,
    /// The same at each merge base, or why there is none.
    pub base_formats: Result<Vec<Formats>, Reason>,
}
