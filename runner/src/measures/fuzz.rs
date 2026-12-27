//! The unit `fuzz`. Its rows stand in `measures/fuzz.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("fuzz"));
