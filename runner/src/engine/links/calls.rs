//! Finds the item behind each call.

use super::super::answer::Reason;
use super::super::{Project, Work};
use super::{CallLinks, ImportGraph, NameUses};

/// Finds the target of each call of `project`.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn call_links(
    _project: &Project,
    _imports: &ImportGraph,
    _uses: &NameUses,
    _work: &Work,
) -> Result<CallLinks, Reason> {
    Err(Reason::NotBuilt)
}
