//! The unit `types`. Its rows stand in `measures/types.toml`.

mod cohesion;
mod connections;
mod members;
#[cfg(test)]
mod method_tests;
mod responses;
#[cfg(test)]
mod tests;

use super::graph::{RowAnswer, answer_all, is_answered};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::Project;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;
use crate::engine::facts::{FileRecord, SourceLanguage, TypeDecl, TypeForm};

/// The unit.
pub(super) const UNIT: Types = Types;
const NAME: UnitName = UnitName("types");
const ROWS: &[RowAnswer] = &[(
    &[
        cohesion::PAIRS,
        cohesion::NORMAL,
        connections::ROW,
        responses::ROW,
    ],
    cohesion::answer,
)];

#[derive(Clone, Copy, Debug)]
pub(super) struct Types;
impl Unit for Types {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        is_answered(ROWS, row)
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        members::visibility(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        answer_all(ROWS, view, out);
        Ok(())
    }
}

/// Interfaces, protocols, traits and Python classes directly based on ABC.
pub(super) fn interface(project: &Project, record: &FileRecord, ty: &TypeDecl) -> bool {
    ty.form == TypeForm::Interface
        || record.language == SourceLanguage::Python
            && ty.bases.of(&record.bases).iter().any(|&name| {
                project
                    .name(name)
                    .rsplit('.')
                    .next()
                    .is_some_and(|s| s.trim() == "ABC")
            })
}
