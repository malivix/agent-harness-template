//! The `Note` type.

use super::NameId;
use crate::measures::UnitName;

/// Something that a unit wrote down while a file was read. Only that unit gives it a meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// Who wrote it.
    pub unit: UnitName,
    /// What it is, as the unit counts.
    pub kind: u16,
    /// The line.
    pub line: u32,
    /// A name.
    pub name: Option<NameId>,
    /// A number.
    pub value: i64,
}
