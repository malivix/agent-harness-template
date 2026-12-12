//! Where one verification run keeps its records.

use std::path::{Path, PathBuf};

use crate::config::project::{self, Project};
use crate::verify::logs;

/// Resolve these folders before any step runs. A step can change the project file
/// or create a Cargo manifest. Only the next run should use the new location.
#[derive(Debug)]
pub(super) struct RecordPaths<'a> {
    pub root: &'a Path,
    pub gate: PathBuf,
    pub report: PathBuf,
}

impl<'a> RecordPaths<'a> {
    pub(super) fn new(root: &'a Path, project: &Project) -> Self {
        // A checkout without a project file retains the original xtask layout.
        let scratch = if root.join(project::FILE).is_file() {
            project.scratch(root)
        } else {
            root.join("target")
        };
        Self::from_scratch(root, &scratch)
    }

    pub(super) fn from_scratch(root: &'a Path, scratch: &Path) -> Self {
        Self {
            root,
            gate: scratch.join(logs::RECORDS),
            report: scratch.join(logs::REPORT_RECORDS),
        }
    }
}
