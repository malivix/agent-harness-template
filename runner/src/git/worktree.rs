//! Worktree helpers for builds and `workon` (harness.md section 4.2).
//!
//! Each helper runs git as a program with an argument list. A path or a start ref that git
//! takes from the caller follows `--end-of-options`, so git never reads it as an option.
//! None of them commits, pushes, merges or deletes a branch.

use std::path::{Path, PathBuf};

use super::{resolve, run, run_ok};
use crate::exit::HarnessError;

/// Whether the local branch `refs/heads/<branch>` exists.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn branch_exists(root: &Path, branch: &str) -> Result<bool, HarnessError> {
    Ok(resolve(root, &format!("refs/heads/{branch}"))?.is_some())
}

/// Runs `git worktree add --no-track -b <branch> --end-of-options <path> <start>` in `root`.
///
/// `--no-track` keeps the new branch from pushing to the start branch. The inner `Err` holds
/// git's stderr when git refuses, such as for a start ref that names no commit.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn add(
    root: &Path,
    branch: &str,
    path: &Path,
    start: &str,
) -> Result<Result<(), String>, HarnessError> {
    let path_text = path.to_string_lossy();
    let args = [
        "worktree",
        "add",
        "--quiet",
        "--no-track",
        "-b",
        branch,
        "--end-of-options",
        &path_text,
        start,
    ];
    Ok(refusal_of(&run(root, &args)?))
}

/// Runs `git worktree remove --end-of-options <path>` in `root`, without `--force`. The branch
/// stays. The inner `Err` holds git's stderr when git refuses.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn remove(root: &Path, path: &Path) -> Result<Result<(), String>, HarnessError> {
    let path_text = path.to_string_lossy();
    let args = ["worktree", "remove", "--end-of-options", &path_text];
    Ok(refusal_of(&run(root, &args)?))
}

/// `Ok` for a git run that exited 0, else git's stderr.
fn refusal_of(output: &std::process::Output) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Keep compilation paths stable across runs. Only the name repeats.
/// Git can still own a missing path after an interrupted checkout.
pub(crate) fn reserve_build(
    root: &Path,
    path: &Path,
    failed: fn(std::io::Error) -> HarnessError,
) -> Result<PathBuf, HarnessError> {
    match super::reserve_directory(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return super::reserve_checkout(path).map_err(failed);
        }
        Err(error) => return Err(failed(error)),
    }
    let registered = worktrees(root).and_then(|trees| {
        let reserved = path.canonicalize().map_err(failed)?;
        Ok(trees.iter().any(|(_, dir)| {
            dir == path || dir.canonicalize().is_ok_and(|actual| actual == reserved)
        }))
    });
    if matches!(registered, Ok(false)) {
        return Ok(path.to_owned());
    }
    // Drop only the empty reservation, never a Git registration or its contents.
    std::fs::remove_dir(path).map_err(failed)?;
    registered?;
    super::reserve_checkout(path).map_err(failed)
}

/// Each worktree of the repository at `root`, main checkout first, as its branch and path.
///
/// The branch is the short name, `(detached)` for a detached `HEAD` or `(bare)` for a bare
/// repository.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn worktrees(root: &Path) -> Result<Vec<(String, PathBuf)>, HarnessError> {
    let text = run_ok(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut found = Vec::new();
    let mut current: Option<(String, PathBuf)> = None;
    for field in text.split('\0') {
        if let Some(path) = field.strip_prefix("worktree ") {
            found.extend(current.take());
            current = Some(("(detached)".to_owned(), PathBuf::from(path)));
        } else if let Some((label, _)) = current.as_mut() {
            if let Some(branch) = field.strip_prefix("branch ") {
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .clone_into(label);
            } else if field == "bare" {
                "(bare)".clone_into(label);
            }
        }
    }
    found.extend(current);
    Ok(found)
}

/// Whether the checkout at `dir` has uncommitted changes, untracked files included.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn has_changes(dir: &Path) -> Result<bool, HarnessError> {
    let text = run_ok(dir, &["status", "--porcelain", "--untracked-files=all"])?;
    Ok(!text.trim().is_empty())
}

/// The count of commits of `HEAD` at `dir` that no remote-tracking branch and no local
/// default branch hold.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a default branch that starts with `-`.
pub fn unheld_commits(dir: &Path, default_branch: &str) -> Result<u64, HarnessError> {
    super::reject_option(default_branch)?;
    let local = format!("refs/heads/{default_branch}");
    let mut args = vec!["rev-list", "--count", "HEAD", "--not", "--remotes"];
    if resolve(dir, &local)?.is_some() {
        args.push(&local);
    }
    let text = run_ok(dir, &args)?;
    text.trim()
        .parse()
        .map_err(|error| HarnessError::Environment {
            what: format!("git rev-list gave `{}`: {error}", text.trim()),
            install: "install git and run harness inside a git checkout".to_owned(),
        })
}
