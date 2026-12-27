//! The `Unit` trait.

use std::fmt;

use super::{Answers, MeasureId, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;

/// One computation that answers several rows of the catalog.
///
/// A unit is one source file, one catalog file and one folder of fixtures. Which facts it may
/// use stands in the catalog, for each row: the engine computes only what the due rows declare.
pub trait Unit: Sync + fmt::Debug {
    /// Its name.
    fn name(&self) -> UnitName;

    /// False for a row of its catalog that is only planned. Such a row is unknown, `run` is not
    /// asked for it, and no fact is read for it.
    fn builds(&self, _row: MeasureId) -> bool {
        true
    }

    /// Runs while each file is read, for the head and old versions alike. It sees one file and
    /// writes notes, which `run` finds in the records. It must take linear time.
    ///
    /// # Errors
    ///
    /// The error of [`Notes::add`]. The file then counts as not read.
    fn read(&self, _file: &FileText<'_>, _notes: &mut Notes<'_>) -> Result<(), Reason> {
        Ok(())
    }

    /// Runs once over the joined facts.
    ///
    /// Call [`Answers::looked`] for each row that was looked at, also when nothing was found: a
    /// row without it is unknown.
    ///
    /// # Errors
    ///
    /// The first error of the view or of `Work::draw`. Then all rows of the unit are incomplete:
    /// what was found stays found, and nothing is clear.
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason>;
}
