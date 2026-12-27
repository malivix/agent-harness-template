//! The `UnitEntry` type.

use super::Unit;

/// A unit with its part of the catalog.
#[derive(Clone, Copy, Debug)]
pub struct UnitEntry {
    /// The unit.
    pub unit: &'static dyn Unit,
    /// Its catalog file.
    pub catalog: &'static str,
}
