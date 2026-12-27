//! The `UnresolvedImport` type.

use super::super::Project;
use super::super::answer::{Gap, LineRange, Reason};
use super::super::facts::FileId;

/// An import of which nobody can say where it leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnresolvedImport {
    /// The file with the import.
    pub from: FileId,
    /// Its row in the record of the file.
    pub import: u32,
    /// It leads to the project or to the language. No package from outside is meant.
    pub is_inside: bool,
}

impl UnresolvedImport {
    /// Its place, as something that nobody can judge.
    #[must_use]
    pub fn gap(&self, project: &Project) -> Gap {
        let import = project.record(self.from);
        let import = import.and_then(|record| record.imports.get(self.import as usize));
        let whole = project.sources().file(self.from).map_or_else(
            || Gap::whole(Reason::UnclearLink),
            |file| Gap::file(&file.path, Reason::UnclearLink),
        );
        Gap {
            lines: import.map(|import| LineRange::one(import.line)),
            ..whole
        }
    }
}
