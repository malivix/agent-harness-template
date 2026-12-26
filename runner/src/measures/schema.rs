//! The unit `schema`. Its rows stand in `measures/schema.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("schema"));
