//! The `NotBuiltUnit` type.

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;

/// The place of a unit that is planned. All its rows are unknown.
#[derive(Clone, Copy, Debug)]
pub struct NotBuiltUnit(pub UnitName);

impl Unit for NotBuiltUnit {
    fn name(&self) -> UnitName {
        self.0
    }

    fn builds(&self, _row: MeasureId) -> bool {
        false
    }

    fn run(&self, _view: &View<'_>, _out: &mut Answers<'_>) -> Result<(), Reason> {
        Err(Reason::NotBuilt)
    }
}
