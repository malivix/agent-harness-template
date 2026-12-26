//! The past values of a row.

mod past_value;

pub use past_value::PastValue;

use std::path::Path;

use super::answer::Reason;
use crate::measures::MeasureId;

/// The last values of `row`, at most `count`, oldest first, from the ledger at `ledger_root`.
///
/// # Errors
///
/// [`Reason::TooFewValues`] when there is none, [`Reason::Unreadable`] or [`Reason::NotBuilt`].
pub fn past(_ledger_root: &Path, _row: MeasureId, _count: usize) -> Result<Vec<PastValue>, Reason> {
    Err(Reason::NotBuilt)
}
