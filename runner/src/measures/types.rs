//! The unit `types`. Its rows stand in `measures/types.toml`.

mod access;
#[cfg(test)]
mod access_tests;
mod cohesion;
mod connections;
#[cfg(test)]
mod design_tests;
mod family;
#[cfg(test)]
mod family_tests;
mod members;
#[cfg(test)]
mod method_tests;
mod parts;
#[cfg(test)]
mod parts_tests;
#[cfg(test)]
mod relation_tests;
mod relations;
mod responses;
mod states;
#[cfg(test)]
mod states_tests;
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
const ROWS: &[RowAnswer] = &[
    (&[states::ROW], states::answer),
    (&[access::FOREIGN, access::MISSED], access::answer),
    (
        &[family::design::FACTORS, family::design::QUALITY],
        family::design::answer,
    ),
    (&[parts::ROW], parts::answer),
    (&[family::SIZE, family::REFUSED], family::answer),
    (
        &[relations::CBO, relations::BOTH, relations::H],
        relations::answer,
    ),
    (
        &[
            cohesion::PAIRS,
            cohesion::NORMAL,
            connections::ROW,
            responses::ROW,
        ],
        cohesion::answer,
    ),
];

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
        let code = super::marks::code::Code::new(file);
        members::visibility(&code, notes)?;
        family::notes(&code, notes)?;
        access::variants(&code, notes)?;
        states::notes(&code, notes)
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

/// Keep head-only results available when a base is missing or unreadable.
struct Comparison<'a> {
    rows: [MeasureId; 2],
    scopes: super::shape::types::Scopes<'a>,
    projects: Result<&'a [Project], Reason>,
}

impl<'a> Comparison<'a> {
    fn new(view: &View<'a>, out: &Answers<'_>, rows: [MeasureId; 2]) -> Self {
        let projects = if rows.iter().any(|&id| out.is_due(id)) {
            view.bases()
        } else {
            Ok(&[][..])
        };
        let scopes = super::shape::types::Scopes::new(view, projects.map_or(0, <[Project]>::len));
        Self {
            rows,
            scopes,
            projects,
        }
    }

    fn run<T>(
        &self,
        view: &View<'a>,
        out: &mut Answers<'_>,
        read: impl Fn(
            &'a Project,
            &super::shape::types::Scopes<'a>,
            &crate::engine::Work,
        ) -> Result<T, Reason>,
        report: impl FnOnce(&View<'a>, &mut Answers<'_>, &[T], &[Project]),
    ) {
        if !self.rows.iter().any(|&id| out.is_due(id)) {
            return;
        }
        let result = view.remaining(|part| {
            let projects = self.projects?;
            if projects.is_empty() {
                return Err(Reason::NoMergeBase);
            }
            let bases = projects
                .iter()
                .map(|p| read(p, &self.scopes, part.work()))
                .collect::<Result<Vec<_>, _>>()?;
            report(part, out, &bases, projects);
            Ok(())
        });
        if let Err(why) = result {
            for id in self.rows {
                if out.is_due(id) {
                    out.unknown(id, crate::engine::answer::Gap::whole(why));
                }
            }
        }
    }
}
