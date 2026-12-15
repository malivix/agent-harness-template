//! A queued PR can start after the target branch has absorbed the PR head.
//! Keep the comparison at the first parent of the preview that CI checked out.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use super::event;
use crate::exit::HarnessError;
use crate::git;
use crate::github::PullRequest;

/// One checked event per process. Keep the payload out of diagnostics.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Verified {
    pub(super) base: git::ObjectId,
    pub(super) checkout: git::ObjectId,
    pub(super) target: git::ObjectId,
    pub(super) branch: String,
    pub(super) event: Arc<str>,
}

impl std::fmt::Debug for Verified {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Verified")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Preview {
    pull_request: Pull,
}

#[derive(Deserialize)]
struct Pull {
    number: u64,
    base: Base,
    head: Head,
}

#[derive(Deserialize)]
struct Base {
    #[serde(rename = "ref")]
    name: String,
    sha: String,
}

#[derive(Deserialize)]
struct Head {
    sha: String,
}

fn unavailable(reason: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot verify the pull request preview ({reason})"),
        install: "check out the event merge with full history and fetch the target branch"
            .to_owned(),
    }
}

/// Resolve only GitHub PR merge refs. Direct branch runs keep their Git comparison.
pub(super) fn resolve(
    root: &Path,
    vars: &[(OsString, OsString)],
) -> Result<Option<Verified>, HarnessError> {
    let reference = event::var(vars, "GITHUB_REF").unwrap_or_default();
    if !event::is_pull_request(vars)
        || !reference.starts_with("refs/pull/")
        || !reference.ends_with("/merge")
    {
        return Ok(None);
    }
    let text = event::read(vars)?;
    let preview: Preview = serde_json::from_str(&text).map_err(|error| {
        unavailable(&format!(
            "invalid event at line {} column {}",
            error.line(),
            error.column()
        ))
    })?;
    let pull = preview.pull_request;
    let sha = event::var(vars, "GITHUB_SHA").ok_or_else(|| unavailable("missing GITHUB_SHA"))?;
    if reference != format!("refs/pull/{}/merge", pull.number)
        || pull.base.name.is_empty()
        || event::var(vars, "GITHUB_BASE_REF")
            .is_some_and(|name| !name.is_empty() && name != pull.base.name)
    {
        return Err(unavailable("event and branch names disagree"));
    }
    // The commits check uses the event head only for a recognized PR.
    // Otherwise it would count the preview merge as a branch commit.
    let repository = event::var(vars, "GITHUB_REPOSITORY").unwrap_or_default();
    if PullRequest::from_ref(reference, repository).is_none() {
        return Err(HarnessError::Environment {
            what: "cannot verify the pull request preview (missing or invalid `GITHUB_REPOSITORY`)"
                .to_owned(),
            install: "set `GITHUB_REPOSITORY` to the target repository in `owner/name` form"
                .to_owned(),
        });
    }
    let Some(target) =
        git::preview_target(root, &pull.base.name, sha, &pull.base.sha, &pull.head.sha)?
    else {
        return Err(unavailable(
            "checkout or target history disagrees with the event",
        ));
    };
    Ok(Some(Verified {
        checkout: git::ObjectId::parse(sha).ok_or_else(|| unavailable("invalid preview ID"))?,
        target,
        base: git::ObjectId::parse(&pull.base.sha)
            .ok_or_else(|| unavailable("invalid first parent"))?,
        branch: pull.base.name,
        event: Arc::from(text),
    }))
}
