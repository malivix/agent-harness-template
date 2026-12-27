//! The unit `marks`: what a change writes into the code to silence a tool, to leave something out
//! or to confuse a reader. Its rows stand in `measures/marks.toml`.
//!
//! [`Unit::read`] notes what stands in each changed file, and [`seen::report`] compares both sides.

mod atoms;
pub(super) mod code;
mod noise;
pub(super) mod remark;
mod repeats;
pub(super) mod seen;
mod silences;
mod stubs;
mod unsafe_code;
mod unsafe_crates;

use super::changed::is_changed;
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::{FileRecord, FileText, SourceLanguage};
use code::Code;
use remark::Remark;

/// The unit.
pub(super) const UNIT: Marks = Marks;

/// Answers the eight rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct Marks;

const NAME: UnitName = UnitName("marks");

const STUB: u16 = 0;
const SILENCE: u16 = 1;
const ESCAPE: u16 = 2;
const ATOM: u16 = 3;
const NOISE: u16 = 4;
const UNSAFE: u16 = 5;
const REPEAT: u16 = 6;
const PACKAGE: u16 = 7;
/// The value of a constant. It belongs to no row.
const CONSTANT: u16 = 8;

/// The rows in the order of the numbers above.
const ROWS: &[MeasureId] = &[
    MeasureId("commented-code-and-stubs"),
    MeasureId("suppressed-warnings"),
    MeasureId("type-escapes"),
    MeasureId("atoms-of-confusion"),
    MeasureId("comment-noise"),
    MeasureId("unsafe-code"),
    MeasureId("literals-and-clumps"),
    MeasureId("unsafe-package"),
];

/// Something that stands in a file.
pub(super) struct Mark {
    kind: u16,
    line: u32,
    text: String,
}

impl Mark {
    pub(super) fn new(kind: u16, line: u32, text: &str) -> Self {
        let text = text.to_owned();
        Self { kind, line, text }
    }

    /// Writes all of them down.
    pub(super) fn note(marks: &[Self], notes: &mut Notes<'_>) -> Result<(), Reason> {
        let mut marks = marks.iter();
        marks.try_for_each(|mark| notes.add(mark.kind, mark.line, Some(&mark.text), 0))
    }
}

impl Unit for Marks {
    fn name(&self) -> UnitName {
        NAME
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        repeats::note_constants(file, notes)?;
        if !is_changed(file.file) {
            return Ok(());
        }
        let code = Code::new(file);
        let remarks = Remark::all(&code);
        let mut marks = Vec::new();
        stubs::find(&code, &remarks, &mut marks);
        silences::find(&code, &remarks, &mut marks);
        atoms::find(&code, &mut marks);
        noise::find(&code, &remarks, &mut marks)?;
        unsafe_code::find(&code, &mut marks);
        Mark::note(&marks, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        seen::looked(view, ROWS, reads, out);
        let allowed = unsafe_crates::Allowed::of(view, ROWS[usize::from(UNSAFE)], out);
        let noted = |record: &FileRecord| {
            let mut own = seen::noted(NAME, record);
            own.retain(|one| {
                one.row != CONSTANT && (one.row != UNSAFE || !allowed.has(record.file))
            });
            for one in own.iter_mut().filter(|one| one.row == STUB) {
                one.kind = stubs::open_kind(view.head().name(one.name));
            }
            own
        };
        let words = |one: &seen::Seen| view.head().name(one.name).to_owned();
        seen::report(view, ROWS, &noted, &words, out)?;
        repeats::run(view, out)
    }
}

/// Two rows are about one language alone.
fn reads(row: MeasureId, record: &FileRecord) -> bool {
    if row == ROWS[usize::from(UNSAFE)] {
        record.language == SourceLanguage::Rust
    } else {
        row != ROWS[usize::from(PACKAGE)] || record.language == SourceLanguage::Go
    }
}

#[cfg(test)]
mod tests;
