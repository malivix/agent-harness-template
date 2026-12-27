//! The unit `handlers`: what a change does with an error that it caught. Its rows stand in
//! `measures/handlers.toml`.
//!
//! All rows share one list of the places that take an error, see [`Caught`].

mod caught;
mod rules;

use super::changed::{changed, is_changed};
use super::marks::Mark;
use super::marks::code::Code;
use super::marks::remark::Remark;
use super::marks::seen;
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FileRecord, FileText, SourceLanguage};
use caught::Caught;

/// The unit.
pub(super) const UNIT: Handlers = Handlers;

/// Answers the three rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Handlers;

const NAME: UnitName = UnitName("handlers");

const SWALLOWED: u16 = 0;
const BROAD: u16 = 1;
const LOST: u16 = 2;
/// The handlers of the file were not read. It belongs to no row.
const UNREAD: u16 = 3;

/// The rows in the order of the numbers above.
const ROWS: &[MeasureId] = &[
    MeasureId("swallowed-errors"),
    MeasureId("overbroad-handler"),
    MeasureId("lost-cause"),
];

impl Unit for Handlers {
    fn name(&self) -> UnitName {
        NAME
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        if !is_changed(file.file) {
            return Ok(());
        }
        let code = Code::new(file);
        let remarks = Remark::all(&code);
        let mut marks = Vec::new();
        let Ok(all) = Caught::all(&code) else {
            return notes.add(UNREAD, 1, None, 0);
        };
        for own in all {
            if !code.is_test(own.first) {
                marks.extend(rules::judge(&code, &own, &remarks));
            }
        }
        if file.language == SourceLanguage::Rust {
            rules::dropped(&code, &remarks, &mut marks);
        }
        Mark::note(&marks, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        seen::looked(view, ROWS, reads, out);
        for side in std::iter::once(view.head()).chain(view.bases()?) {
            let is_unread = |record: &FileRecord| {
                let mut notes = record.notes_of(NAME).iter();
                notes.any(|note| note.kind == UNREAD)
            };
            for (file, _) in changed(view, side).filter(|(_, own)| is_unread(own)) {
                for &row in ROWS {
                    out.unknown(row, Gap::file(&file.path, Reason::OutOfFuel));
                }
            }
        }
        let words = |one: &seen::Seen| view.head().name(one.name).to_owned();
        seen::report(view, ROWS, &|record| seen::noted(NAME, record), &words, out)
    }
}

/// Rust and Go name the kind of each error that they take.
fn reads(row: MeasureId, record: &FileRecord) -> bool {
    let has_root = !matches!(record.language, SourceLanguage::Rust | SourceLanguage::Go);
    row != ROWS[usize::from(BROAD)] || has_root
}
