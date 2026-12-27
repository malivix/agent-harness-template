//! The unit `named_tests`. Its rows stand in `measures/named_tests.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("named_tests"));
