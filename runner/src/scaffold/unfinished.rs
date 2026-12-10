//! The mark of a `harness init` that has not finished. `init` sets it before it writes a file
//! and clears it once the lock is there, so a run that failed in between can run again and
//! `harness sync` does not go on from it.

use std::path::Path;

use super::adopt::ProjectFile;
use crate::exit::HarnessError;

/// The mark's path.
const FILE: &str = ".harness/state/init-unfinished";
/// The text of a mark whose run wrote the project file.
const NEW: &str = "new\n";

/// True when an `init` of the project at `root` has not finished.
#[must_use]
pub fn found(root: &Path) -> bool {
    root.join(FILE).is_file()
}

/// Sets the mark. `project_file` says whose project file it is, and so does the answer: after
/// a run that failed, a project file that run wrote still counts as new.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the mark cannot be written.
pub fn begin(root: &Path, project_file: ProjectFile) -> Result<ProjectFile, HarnessError> {
    let before = std::fs::read_to_string(root.join(FILE)).unwrap_or_default();
    let whose = if before == NEW {
        ProjectFile::New
    } else {
        project_file
    };
    let text = match whose {
        ProjectFile::New => NEW,
        ProjectFile::Kept => "kept\n",
    };
    crate::sync::write_file(&root.join(FILE), text)?;
    Ok(whose)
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
