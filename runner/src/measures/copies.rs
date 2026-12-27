//! The unit `copies`: whether the change copied code, or edited one copy and left the other. Its
//! rows stand in `measures/copies.toml`.
//!
//! All rows start from the blocks of the engine's search, which compared the text.

mod code;
mod edits;
mod growth;
mod left_behind;
mod near;
mod new_copies;
#[cfg(test)]
mod tests;
mod twins;

use std::collections::BTreeSet;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Project;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{FileId, RowRef};
use code::Codes;

/// The unit.
pub(super) const UNIT: Copies = Copies;

/// Answers the rows about copies.
#[derive(Clone, Copy, Debug)]
pub(super) struct Copies;

/// What a row could not judge, each once.
type Open = BTreeSet<Gap>;

/// One row: its name and its answer. An error of a row is a gap of that row alone.
type Answer = fn(&mut Codes<'_>, &mut Answers<'_>, &mut Open) -> Result<(), Gap>;

const ROWS: &[(MeasureId, Answer)] = &[
    (left_behind::ROW, left_behind::answer),
    (new_copies::ROW, new_copies::answer),
    (near::ROW, near::answer),
];

impl Unit for Copies {
    fn name(&self) -> UnitName {
        UnitName("copies")
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let mut codes = Codes::new(view);
        for &(row, answer) in ROWS {
            if !out.is_due(row) {
                continue;
            }
            out.looked(row, 0);
            let mut open = Open::new();
            let answered = answer(&mut codes, out, &mut open);
            open.extend(answered.err());
            for gap in open {
                out.unknown(row, gap);
            }
        }
        Ok(())
    }
}

fn file_gap(view: &View<'_>, file: FileId, reason: Reason) -> Gap {
    let source = view.sources().file(file);
    source.map_or(Gap::whole(reason), |own| Gap::file(&own.path, reason))
}

fn name_of(project: &Project, file: FileId, row: u32) -> &str {
    let function = project.function(RowRef { file, row });
    function.map_or("", |own| project.name(own.name))
}
