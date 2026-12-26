//! Finds the file behind each import.

use super::super::answer::Reason;
use super::super::{Project, ProjectSettings, Work};
use super::ImportGraph;

/// Resolves all imports of `project`.
///
/// # Errors
///
/// [`Reason::WorkLimit`], [`Reason::Deadline`] or [`Reason::NotBuilt`].
pub fn imports(
    _project: &Project,
    _settings: &ProjectSettings,
    _work: &Work,
) -> Result<ImportGraph, Reason> {
    Err(Reason::NotBuilt)
}
