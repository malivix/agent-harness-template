//! The unit `overlay`. Its rows stand in `measures/overlay.toml`.
//!
//! The adapter has run the tests and compared the sides, so each fact is a finding.

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

/// The unit.
pub(super) const UNIT: Overlay = Overlay;

const NAME: &str = "overlay";

/// Speaks for the tests that ran on the code of the other side.
#[derive(Clone, Copy, Debug)]
pub(super) struct Overlay;

impl Unit for Overlay {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        for row in ["fix-red-green", "old-tests-respected"] {
            super::tool_reports::findings(view, answers, MeasureId(row), NAME);
        }
        Ok(())
    }
}
