//! What judges uncommitted work when `HEAD` is the merge base.

use std::path::Path;

use crate::checks::CheckContext;
use crate::config::project::Project;
use crate::exit::HarnessError;

/// The commit `HEAD` and its copy of `harness/project.toml`. An open edit of that file cannot
/// loosen how the change is judged.
#[derive(Debug)]
pub(super) struct HeadPolicy {
    head: String,
    policy: Project,
}

impl HeadPolicy {
    pub(super) fn read(root: &Path, head: &str, own: &Project) -> Result<Self, HarnessError> {
        Ok(Self {
            head: head.to_owned(),
            policy: Project::load_trusted(root, Some(head), own)?,
        })
    }

    /// `run`, with `HEAD` as the merge base.
    pub(super) fn context<'a>(&'a self, run: &CheckContext<'a>) -> CheckContext<'a> {
        CheckContext {
            merge_base: Some(&self.head),
            policy: &self.policy,
            ..*run
        }
    }
}
