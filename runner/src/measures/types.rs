//! The unit `types`. Its rows stand in `measures/types.toml`.

use super::{NotBuiltUnit, UnitName};
use crate::engine::Project;
use crate::engine::facts::{FileRecord, SourceLanguage, TypeDecl, TypeForm};

/// The unit.
pub(super) const UNIT: NotBuiltUnit = NotBuiltUnit(UnitName("types"));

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
