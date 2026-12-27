//! The unit `history`. Its rows stand in `measures/history.toml`.
//!
//! `change-size` is among them because its limit is a rank among the changes of 12 months, and a run
//! reads only the commits of this change. The name of today's check, "changed lines", leads to it.

use super::{NotBuiltUnit, UnitName};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("history"));
