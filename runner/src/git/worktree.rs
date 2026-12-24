//! Worktree helpers for builds and `workon` (harness.md).
//!
//! Each helper runs git as a program with an argument list. A path or a start ref that git
//! takes from the caller follows `--end-of-options`, so git never reads it as an option.
//! None of them commits, pushes, merges or deletes a branch.

use std::path::{Path, PathBuf};

use super::{resolve, run_hookless, run_hookless_ok, run_ok};
use crate::exit::HarnessError;

/// Whether the local branch `refs/heads/<branch>` exists.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn branch_exists(root: &Path, branch: &str) -> Result<bool, HarnessError> {
    Ok(resolve(root, &format!("refs/heads/{branch}"))?.is_some())
}

/// The remote-tracking branch with the name `branch`, such as `origin/feat/a`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn remote_branch(root: &Path, branch: &str) -> Result<Option<String>, HarnessError> {
    let place = format!("refs/remotes/*/{branch}");
    let args = ["for-each-ref", "--count=1", "--format=%(refname)", &place];
    let text = run_ok(root, &args)?;
    Ok(text.trim().strip_prefix("refs/remotes/").map(str::to_owned))
}

/// Whether a merge of `HEAD` at `dir` into `target` would change nothing, as after a squash
/// merge. False when git cannot tell: a conflict, or git before 2.38.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or `target` names no commit.
pub fn adds_nothing_to(dir: &Path, target: &str) -> Result<bool, HarnessError> {
    let merged = run_hookless(dir, &["merge-tree", "--write-tree", target, "HEAD"])?;
    let tree = run_ok(dir, &["rev-parse", &format!("{target}^{{tree}}")])?;
    let text = String::from_utf8_lossy(&merged.stdout);
    Ok(merged.status.success() && text.trim() == tree.trim())
}

/// Whether a local branch holds the commit that is checked out at `dir`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn is_on_a_branch(dir: &Path) -> Result<bool, HarnessError> {
    let args = [
        "for-each-ref",
        "--count=1",
        "--contains",
        "HEAD",
        "refs/heads",
    ];
    Ok(!run_ok(dir, &args)?.trim().is_empty())
}

/// Runs `git worktree add --end-of-options <path> <branch>` in `root`, with no hook, for a
/// branch that exists. Git refuses when another worktree has it checked out.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn reopen(root: &Path, branch: &str, path: &Path) -> Result<Result<(), String>, HarnessError> {
    let path_text = path.to_string_lossy();
    let args = [
        "worktree",
        "add",
        "--quiet",
        "--end-of-options",
        &path_text,
        branch,
    ];
    Ok(refusal_of(&run_hookless(root, &args)?))
}

/// Runs `git worktree add --no-track -b <branch> --end-of-options <path> <start>` in `root`,
/// with no hook.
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
    Ok(refusal_of(&run_hookless(root, &args)?))
}

/// Runs `git worktree remove --end-of-options <path>` in `root`, without `--force` and with no
/// hook. The branch stays. The inner `Err` holds git's stderr when git refuses.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn remove(root: &Path, path: &Path) -> Result<Result<(), String>, HarnessError> {
    let path_text = path.to_string_lossy();
    let args = ["worktree", "remove", "--end-of-options", &path_text];
    Ok(refusal_of(&run_hookless(root, &args)?))
}

/// `Ok` for a git run that exited 0, else git's stderr.
fn refusal_of(output: &std::process::Output) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

const LIST: &[&str] = &["worktree", "list", "--porcelain", "-z"];

/// Prepare the registration check for a bounded build or inventory.
pub(crate) fn list_command(root: &Path) -> std::process::Command {
    let mut list = super::command(root, super::Index::Drop);
    list.args(LIST);
    list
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
    let text = run_ok(root, LIST)?;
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

/// [`worktrees`], with the bookmark in place of `(detached)` in a jj workspace.
///
/// # Errors
///
/// Returns the errors of [`worktrees`].
pub fn named_worktrees(root: &Path) -> Result<Vec<(String, PathBuf)>, HarnessError> {
    let mut found = worktrees(root)?;
    for (label, path) in &mut found {
        if label == "(detached)" && path.join(".jj").is_dir() {
            *label = super::current_branch(path)?.unwrap_or_else(|| label.clone());
        }
    }
    Ok(found)
}

/// Whether the checkout at `dir` has uncommitted changes, untracked files included.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn has_changes(dir: &Path) -> Result<bool, HarnessError> {
    let text = run_hookless_ok(dir, &["status", "--porcelain", "--untracked-files=all"])?;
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
