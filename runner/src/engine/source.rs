//! The files of a run: what Git lists, which class they have and what the change is.

mod checkout;

pub use checkout::Checkout;

use std::path::Path;

use super::facts::SourceSet;
use super::{Limits, Unread};
use crate::exit::HarnessError;

/// Lists all files at `root` and the old versions of the changed ones. `target` is the branch or
/// commit that the change goes to; without one it is found as `verify` finds it.
///
/// A repository without a base, with too many or with no Git is no error: `Change::bases` says so.
///
/// # Errors
///
/// When `root` cannot be read, or Git fails in a way that leaves no list.
pub fn sources(
    _root: &Path,
    _target: Option<&str>,
    _limits: &Limits,
) -> Result<SourceSet, HarnessError> {
    Err(HarnessError::not_built("the list of source files"))
}

/// The second look, after the last byte was read: what differs from `set` by now. A
/// file that is new stands in `Unread::list`.
///
/// # Errors
///
/// As [`sources`].
pub fn changed_since(_set: &SourceSet) -> Result<Unread, HarnessError> {
    Err(HarnessError::not_built("the second look at the files"))
}
