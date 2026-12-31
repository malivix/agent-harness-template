//! The unit `size`: how long a file or function is and how wide its signature. Its rows stand in
//! `measures/size.toml`.

mod files;
mod written;

use super::shape::functions::{self, Formula, Own};
use super::shape::{formulas, passes, types};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::{Reason, Value};
use crate::engine::facts::{FileText, FunctionFlags, ParameterKind};

pub(super) use files::old_files;
pub(super) use written::weight;

/// The unit.
pub(super) const UNIT: Size = Size;

/// Answers its rows from the counts that the engine keeps.
#[derive(Clone, Copy, Debug)]
pub(super) struct Size;

const NAME: UnitName = UnitName("size");
const WRITTEN: MeasureId = MeasureId("written-type-complexity");

const ROWS: &[(MeasureId, Formula)] = &[
    (MeasureId("function-length"), |own| Some(length(own))),
    (MeasureId("arguments-and-flags"), arguments),
    (WRITTEN, signature),
    (MeasureId("halstead"), |own| Some(formulas::volume(own))),
];

impl Unit for Size {
    fn name(&self) -> UnitName {
        NAME
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        passes::note(file, notes, passes::own_lines)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        functions::answer(view, NAME, ROWS, out)?;
        types::answer(view, WRITTEN, types::Part::WrittenTypes, out)?;
        files::answer(view, out)
    }
}

/// The lines of code without those that only pass on an error.
fn length(own: &Own<'_>) -> Value {
    let lines = u64::from(own.counts().code_lines);
    own.count(lines.saturating_sub(own.passing))
}

/// The parameters that a caller gives. Those of a test are often fixtures that a tool fills in.
fn arguments(own: &Own<'_>) -> Option<Value> {
    if own.function.flags.has(FunctionFlags::TEST) {
        return None;
    }
    let parameters = own.function.parameters.of(&own.record.parameters);
    let given = parameters.iter();
    let given = given.filter(|one| one.kind != ParameterKind::Receiver);
    Some(own.count(given.count() as u64))
}

/// The weight of the largest type in the signature.
fn signature(own: &Own<'_>) -> Option<Value> {
    let parameters = own.function.parameters.of(&own.record.parameters).iter();
    let written = parameters.filter_map(|one| one.written);
    let weights = written
        .chain(own.function.result)
        .map(|text| weight(own.project.name(text), own.record.language));
    weights.max().map(|weight| own.count(weight))
}

#[cfg(test)]
mod tests;
