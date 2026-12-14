//! Pending CI settings in the protected project file.

use std::path::Path;

use serde::Deserialize;

use super::Project;
use crate::exit::HarnessError;

/// An inactive proposal for a pinned, installed runner. Only these keys can
/// move together. Omitted CI keys retain their values at the merge base.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NextCi {
    runner_rev: String,
    runner_fingerprint: Option<String>,
    runner_archive: Option<String>,
    require_runner_binary: Option<bool>,
    setup: Option<Vec<String>>,
}

impl NextCi {
    pub(super) fn validate(&self, project: &Project, path: &Path) -> Result<(), HarnessError> {
        let invalid = |message: &str| HarnessError::Config {
            path: path.to_owned(),
            line: None,
            message: format!("[next_ci] {message}"),
        };
        if !project.harness.dir().is_empty()
            || project.project.runner != "harness"
            || project.harness.template_repo.trim().is_empty()
            || !project.ci.install_harness.trim().is_empty()
        {
            return Err(invalid(
                "needs an installed harness with the default installer",
            ));
        }
        if !crate::git::is_object_id(&self.runner_rev)
            || self.runner_rev != self.runner_rev.to_ascii_lowercase()
        {
            return Err(invalid("needs a full lowercase runner_rev"));
        }
        let fingerprint = self
            .runner_fingerprint
            .as_ref()
            .unwrap_or(&project.ci.runner_fingerprint);
        let archive = self
            .runner_archive
            .as_ref()
            .unwrap_or(&project.ci.runner_archive);
        let required = self
            .require_runner_binary
            .unwrap_or(project.ci.require_runner_binary);
        if (required || !archive.is_empty() || !fingerprint.is_empty()) && !is_digest(fingerprint) {
            return Err(invalid("needs a lowercase SHA-256 runner_fingerprint"));
        }
        if self.runner_rev != project.harness.runner_rev.trim()
            && !fingerprint.is_empty()
            && fingerprint == &project.ci.runner_fingerprint
        {
            return Err(invalid(
                "needs a new runner_fingerprint for a different revision",
            ));
        }
        if !archive.is_empty()
            && !matches!(archive.split_once(':'), Some(("file" | "github", hash)) if is_digest(hash))
        {
            return Err(invalid(
                "needs a file: or github: runner_archive with a lowercase SHA-256",
            ));
        }
        Ok(())
    }
}

/// The lowercase SHA-256 form used for worker files.
pub(crate) fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
