//! Resolve each access once for both the class review and the new member check.
mod foreign;
mod sibling;
mod side;
use super::Comparison;
use crate::engine::answer::{Gap, Reason};
use crate::engine::{Notes, Project};
use crate::measures::marks::code::Code;
use crate::measures::{Answers, MeasureId, View};
use side::Side;

pub(super) const FOREIGN: MeasureId = MeasureId("god-class-feature-envy");
pub(super) const MISSED: MeasureId = MeasureId("forgotten-sibling-field");
const VARIANT: u16 = 7;

/// Rust paths in a match arm or macro are not field accesses.
pub(super) fn variants(code: &Code<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    if code.file.language != crate::engine::facts::SourceLanguage::Rust {
        return Ok(());
    }
    for (at, owner) in code.tokens_with_owner() {
        let Some(row) = owner else { continue };
        if code.is_name(at) && code.text(at + 1) == "::" && code.is_name(at + 2) {
            notes.add(
                VARIANT,
                row,
                Some(&format!("{}::{}", code.text(at), code.text(at + 2))),
                0,
            )?;
        }
    }
    Ok(())
}

pub(super) fn ready(view: &View<'_>, projects: &[Project]) -> bool {
    view.all_files_available()
        && std::iter::once(view.head())
            .chain(projects)
            .all(|p| p.records().iter().all(|f| f.gaps.is_empty()))
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|part| {
        let comparison = Comparison::new(part, out, [FOREIGN, MISSED]);
        let head = Side::read(part.head(), &comparison.scopes, part.work())?;
        comparison.run(part, out, Side::read, |current, result, bases, projects| {
            let complete = ready(current, projects);
            for row in [FOREIGN, MISSED] {
                if !result.is_due(row) {
                    continue;
                }
                let reported = current.remaining(|v| match row {
                    FOREIGN => foreign::show(v, result, &head, bases, projects),
                    _ => sibling::show(v, result, &head, bases),
                });
                if let Err(why) = reported {
                    result.unknown(row, Gap::whole(why));
                } else if complete {
                    result.weighed(row);
                }
            }
        });
        Ok(())
    })
    .map_err(Gap::whole)
}
