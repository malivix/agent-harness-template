//! Copies the functions that flow needs while their file is read.

use super::NameTable;
use super::answer::Reason;
use super::facts::{FileText, KeptFunction};

/// Copies the function at `row` of `file.tree.functions`, with the names in the numbers of
/// `names`.
///
/// # Errors
///
/// As [`NameTable::add`], or [`Reason::NotBuilt`].
pub fn keep(
    _file: &FileText<'_>,
    _row: u32,
    _names: &mut NameTable,
) -> Result<KeptFunction, Reason> {
    Err(Reason::NotBuilt)
}
