//! The text of the task that a change is for.

mod given;

pub use given::Task;

use std::path::Path;

use crate::exit::HarnessError;

/// The task of the change at `root`, or `None` when nobody gave one.
///
/// # Errors
///
/// When it is there and cannot be read.
pub fn task(_root: &Path) -> Result<Option<Task>, HarnessError> {
    Err(HarnessError::not_built("the text of the task"))
}
