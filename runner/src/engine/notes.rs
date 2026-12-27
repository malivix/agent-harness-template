//! The `Notes` type.

use super::NameTable;
use super::answer::Reason;
use super::facts::Note;
use crate::measures::UnitName;

/// Takes what a unit writes down while a file is read.
#[derive(Debug)]
pub struct Notes<'a> {
    unit: UnitName,
    names: &'a mut NameTable,
    into: &'a mut Vec<Note>,
}

impl<'a> Notes<'a> {
    /// The notes of `unit` in one file.
    #[must_use]
    pub fn new(unit: UnitName, names: &'a mut NameTable, into: &'a mut Vec<Note>) -> Self {
        Self { unit, names, into }
    }

    /// Writes one down. `kind` and `value` have the meaning that the unit gives them.
    ///
    /// # Errors
    ///
    /// As [`NameTable::add`].
    pub fn add(
        &mut self,
        kind: u16,
        line: u32,
        name: Option<&str>,
        value: i64,
    ) -> Result<(), Reason> {
        let name = name.map(|text| self.names.add(text)).transpose()?;
        self.into.push(Note {
            unit: self.unit,
            kind,
            line,
            name,
            value,
        });
        Ok(())
    }
}
