//! Settings and operational names that connect product files.
mod codes;
mod early;
mod env;
mod inputs;
mod keys;
mod stale;
#[cfg(test)]
mod tests;
mod undeclared;
mod watch;
mod wires;
pub(super) use wires::{inline_sql, note_surface, surface_kind};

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

pub(super) fn approved<'a>(
    row: MeasureId,
    bases: &'a [crate::config::declared::Declared],
    today: &str,
) -> std::collections::BTreeSet<&'a str> {
    let mut sets = bases.iter().map(|base| {
        base.allowed
            .iter()
            .filter(|a| {
                a.row == row.0
                    && !a.reason.trim().is_empty()
                    && a.until.as_deref().is_none_or(|date| date >= today)
            })
            .map(|a| a.place.as_str())
            .collect::<std::collections::BTreeSet<_>>()
    });
    let mut all = sets.next().unwrap_or_default();
    for set in sets {
        all.retain(|k| set.contains(k));
    }
    all
}

type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (early::ROW, early::answer),
    (undeclared::ROW, undeclared::answer),
    (stale::ROW, |view, out| {
        stale::answer(view, out, crate::clock::now())
    }),
    (env::ROW, |view, out| {
        env::answer(view, out, crate::clock::now())
    }),
    (wires::ROW, wires::answer),
    (codes::ROW, |view, out| {
        codes::answer(view, out, crate::clock::now())
    }),
    (watch::ROW, watch::answer),
];

impl Unit for Settings {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.iter().any(|&(id, _)| id == row)
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        watch::note(file, notes)?;
        keys::note(file, notes)?;
        stale::note(file, notes)?;
        wires::note(file, notes)?;
        codes::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            out.answer_due(&[row], |rows| answer(view, rows));
        }
        Ok(())
    }
}
#[cfg(test)]
mod codes_tests;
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
