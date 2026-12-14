//! A queued PR can start after the target branch has absorbed the PR head.
//! Keep the comparison at the first parent of the preview that CI checked out.

use std::ffi::OsString;
use std::path::Path;

use serde::Deserialize;

use super::event;
use crate::exit::HarnessError;
use crate::git;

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
    branch: Option<&str>,
) -> Result<Option<String>, HarnessError> {
    let reference = event::var(vars, "GITHUB_REF").unwrap_or_default();
    if !event::is_pull_request(vars)
        || !reference.starts_with("refs/pull/")
        || !reference.ends_with("/merge")
    {
        return Ok(None);
    }
    let path = event::var(vars, "GITHUB_EVENT_PATH")
        .ok_or_else(|| unavailable("missing GITHUB_EVENT_PATH"))?;
    let text = std::fs::read_to_string(path)
        .map_err(|error| unavailable(&format!("event file read failed, {}", error.kind())))?;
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
        || branch != Some(pull.base.name.as_str())
    {
        return Err(unavailable("event and branch names disagree"));
    }
    if !git::matches_preview(root, &pull.base.name, sha, &pull.base.sha, &pull.head.sha)? {
        return Err(unavailable(
            "checkout or target history disagrees with the event",
        ));
    }
    Ok(Some(pull.base.sha))
}
