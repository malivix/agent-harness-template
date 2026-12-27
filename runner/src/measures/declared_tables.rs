//! The unit `declared_tables`. Its rows stand in `measures/declared_tables.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("declared_tables"));
