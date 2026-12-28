//! The mark of a `harness init` that has not finished. `init` sets it before it writes a file
//! and clears it once the lock is there, so a run that failed in between can run again and
//! `harness sync` does not go on from it.

use std::path::Path;

use crate::exit::HarnessError;

/// The mark's path.
pub const FILE: &str = ".harness/state/init-unfinished";

/// True when an `init` of the project at `root` has not finished.
#[must_use]
pub fn found(root: &Path) -> bool {
    root.join(FILE).is_file()
}

/// Sets the mark.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the mark cannot be written.
pub fn begin(root: &Path) -> Result<(), HarnessError> {
    crate::sync::write_inside(root, FILE, "unfinished\n")
}

/// Clears the mark, and its folders where they are empty.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the mark cannot be removed.
pub fn end(root: &Path) -> Result<(), HarnessError> {
    let path = root.join(FILE);
    std::fs::remove_file(&path).map_err(|error| super::io_error(&path, &error))?;
    for folder in path.ancestors().skip(1).take(2) {
        // A folder that holds other files stays.
        let _not_empty = std::fs::remove_dir(folder);
    }
    Ok(())
}
