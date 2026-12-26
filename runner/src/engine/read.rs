//! The first pass: all files, on all sides, through the same workers.

use std::sync::Arc;

use super::answer::Reason;
use super::facts::SourceSet;
use super::{ByteSource, Limits, ReadPlan, Reading};

/// Reads every file of `set` that has a language, as `plan` says.
///
/// A file that cannot be read is a gap and no error. The result does not depend on
/// `limits.threads`.
///
/// # Errors
///
/// [`Reason::TooLarge`] when the names of the project do not fit, or [`Reason::NotBuilt`].
pub fn read(
    _set: &Arc<SourceSet>,
    _bytes: &dyn ByteSource,
    _plan: ReadPlan<'_>,
    _limits: &Limits,
) -> Result<Reading, Reason> {
    Err(Reason::NotBuilt)
}
