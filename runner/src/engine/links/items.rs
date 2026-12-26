//! Joins declared names with their uses.

use super::super::answer::Reason;
use super::super::{Project, Work};
use super::{ImportGraph, NameUses};

/// Finds the users of each item of `project`.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn name_uses(
    _project: &Project,
    _imports: &ImportGraph,
    _work: &Work,
) -> Result<NameUses, Reason> {
    Err(Reason::NotBuilt)
}
