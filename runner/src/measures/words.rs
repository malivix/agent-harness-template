//! The unit `words`: whether names and comments tell the truth. Its rows stand in
//! `measures/words.toml`.
//!
//! [`Unit::read`] writes down what the comments of a changed file say. The rest stands in the
//! records.

mod contradiction;
mod docs;
mod fresh;
mod misspelled;
mod stale;
mod units;

use super::changed::{changed, is_changed};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;

/// The unit.
pub(super) const UNIT: Words = Words;

/// Answers the four rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Words;

const NAME: UnitName = UnitName("words");

const STALE: MeasureId = MeasureId("stale-comment");
const CONTRADICTION: MeasureId = MeasureId("name-contradicts-code");
const SPELLING: MeasureId = MeasureId("spelling");
const UNITS: MeasureId = MeasureId("unit-missing-in-name");

/// The comment of a function lists this parameter. The value is the row of the function.
const PARAMETER: u16 = 0;
/// The comment of a function writes this name as code. The value is the row of the function.
const CODE: u16 = 1;
/// A comment for the function at the row in the value names a unit of time.
const TOLD: u16 = 2;
/// The same for the field at the row in the value.
const TOLD_MEMBER: u16 = 3;
/// A word that is misspelled.
const MISSPELLED: u16 = 4;

impl Unit for Words {
    fn name(&self) -> UnitName {
        NAME
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        if !is_changed(file.file) {
            return Ok(());
        }
        docs::note(file, notes)?;
        misspelled::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let files = changed(view, view.head()).count() as u64;
        for row in [STALE, CONTRADICTION, SPELLING, UNITS] {
            out.looked(row, files);
        }
        stale::run(view, out)?;
        fresh::report(view, CONTRADICTION, &contradiction::find, out)?;
        fresh::report(view, UNITS, &units::find, out)?;
        fresh::report(view, SPELLING, &misspelled::find, out)?;
        misspelled::documents(view, out)
    }
}

#[cfg(test)]
mod tests;
