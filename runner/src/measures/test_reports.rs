//! The unit `test_reports`. Its rows stand in `measures/test_reports.toml`.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("test_reports"));
