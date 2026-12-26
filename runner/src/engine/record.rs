//! From the tree of a file to the record that stays.

use super::NameTable;
use super::answer::Reason;
use super::facts::{FileRecord, FileText};
use crate::measures::Unit;

/// Makes the record of `file` and lets `units` write their notes.
///
/// # Errors
///
/// As [`NameTable::add`], the error of a unit, or [`Reason::NotBuilt`].
pub fn record(
    _file: &FileText<'_>,
    _names: &mut NameTable,
    _units: &[&dyn Unit],
) -> Result<FileRecord, Reason> {
    Err(Reason::NotBuilt)
}
