//! The unit `fixtures`. Its rows stand in `measures/fixtures.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("fixtures"));
