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
    rust_on_runner_miss: Option<bool>,
    setup: Option<Vec<String>>,
    setup_fast: Option<Vec<String>>,
    setup_full: Option<Vec<String>>,
    tool_install: Option<super::ToolInstall>,
}

impl NextCi {
    pub(super) fn validate(
        &self,
        project: &Project,
        path: &Path,
        section: &str,
    ) -> Result<(), HarnessError> {
        let invalid = |help: &str| HarnessError::Config {
            path: path.to_owned(),
            line: None,
            message: format!("invalid CI proposal in `[{section}]`\nhelp: {help}"),
        };
        if !project.harness.dir().is_empty()
            || project.project.runner != "harness"
            || project.harness.template_repo.trim().is_empty()
            || !project.ci.install_harness.trim().is_empty()
        {
            return Err(invalid(
                "use an installed `harness` with the default installer",
            ));
        }
        if !crate::git::is_object_id(&self.runner_rev)
            || self.runner_rev != self.runner_rev.to_ascii_lowercase()
        {
            return Err(invalid("set `runner_rev` to a full lowercase commit ID"));
        }
        let fingerprint = self
            .runner_fingerprint
            .as_ref()
            .unwrap_or(&project.ci.runner_fingerprint);
        let archive = self
            .runner_archive
            .as_ref()
            .unwrap_or(&project.ci.runner_archive);
        let is_required = self
            .require_runner_binary
            .unwrap_or(project.ci.require_runner_binary);
        if (is_required || !archive.is_empty() || !fingerprint.is_empty())
            && !is_digest(fingerprint)
        {
            return Err(invalid(
                "set `runner_fingerprint` to a lowercase SHA-256 digest",
            ));
        }
        if self.runner_rev != project.harness.runner_rev.trim()
            && !fingerprint.is_empty()
            && fingerprint == &project.ci.runner_fingerprint
        {
            return Err(invalid(
                "compute a new `runner_fingerprint` for the proposed revision",
            ));
        }
        if !archive.is_empty() && !is_archive_pin(archive) {
            return Err(invalid(
                "use `file:`, `release:` or `github:` and a lowercase SHA-256 digest for `runner_archive`",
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

/// Only a known source and a lowercase digest can enter the CI command.
pub(crate) fn is_archive_pin(value: &str) -> bool {
    matches!(value.split_once(':'), Some(("file" | "github" | "release", hash)) if is_digest(hash))
}
