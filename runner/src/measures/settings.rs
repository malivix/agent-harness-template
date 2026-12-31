//! Settings and operational names that connect product files.
mod early;
mod env;
mod keys;
mod stale;
#[cfg(test)]
mod tests;
mod undeclared;
mod watch;
mod wires;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;
use crate::engine::{Notes, Project};

pub(super) const UNIT: Settings = Settings;
const NAME: UnitName = UnitName("settings");
#[derive(Debug)]
pub(super) struct Settings;

/// Only discard unrelated link uncertainty after inspecting all sources.
fn complete(view: &View<'_>, bases: &[Project]) -> bool {
    let read = |p: &Project| p.records().iter().all(|r| r.gaps.is_empty());
    view.all_files_available() && read(view.head()) && bases.iter().all(read)
}

impl Unit for Settings {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == watch::ROW
            || row == early::ROW
            || row == undeclared::ROW
            || row == stale::ROW
            || row == env::ROW
            || row == wires::ROW
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        watch::note(file, notes)?;
        keys::note(file, notes)?;
        stale::note(file, notes)?;
        wires::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[early::ROW], |rows| early::answer(view, rows));
        out.answer_due(&[undeclared::ROW], |rows| undeclared::answer(view, rows));
        out.answer_due(&[stale::ROW], |rows| {
            stale::answer(view, rows, crate::clock::now())
        });
        out.answer_due(&[env::ROW], |rows| {
            env::answer(view, rows, crate::clock::now())
        });
        out.answer_due(&[wires::ROW], |rows| wires::answer(view, rows));
        out.answer_due(&[watch::ROW], |rows| watch::answer(view, rows));
        Ok(())
    }
}
#[cfg(test)]
mod early_tests;
#[cfg(test)]
mod env_tests;
#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod undeclared_tests;
#[cfg(test)]
mod wires_tests;
