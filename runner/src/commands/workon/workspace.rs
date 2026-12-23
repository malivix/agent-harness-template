//! `harness workon` at a multi-repo workspace root (design D-4).
//!
//! - `workon <repo> <type>/<name> [--from <ref>]` makes a git worktree of the repo at
//!   `<root>/.worktrees/<repo>/<slug>` on a new branch. A repo with no git is refused: edit it in
//!   place, and `harness verify` checks the change against its snapshot.
//! - `workon --list` lists the worktrees of every git repo.
//! - `workon --remove <repo> <type>/<name>` removes one, with the same guards as the
//!   single-repo form.
//!
//! The worktrees sit under the root, not inside the repo, so the root policy rule
//! `multi-repo-outside-worktree` can deny edits under each git repo folder with one plain glob
//! (**Proposed**).

use std::path::{Path, PathBuf};

use super::{create_at, remove_at};
use crate::branch::BranchName;
use crate::commands::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::git::worktree;
use crate::workspace::{RepoAt, WORKTREES, Workspace};

const USAGE: &str = "usage: harness workon <repo> <type>/<name> [--from <ref>] | --list | \
                     --remove <repo> <type>/<name> (at a workspace root)";

fn usage() -> HarnessError {
    HarnessError::Usage(USAGE.to_owned())
}

/// The worktree folder of `branch` in `repo`.
#[must_use]
pub(super) fn worktree_path(root: &Path, repo: &str, branch: &BranchName) -> PathBuf {
    root.join(WORKTREES).join(repo).join(branch.slug())
}

/// Runs the workspace form at `root`.
pub(super) fn run(root: &Path, args: &[String]) -> Result<Report, HarnessError> {
    let workspace = Workspace::load(root)?;
    match args {
        [flag] if flag == "--list" => list(&workspace),
        [flag, repo, name] if flag == "--remove" => {
            let repo = git_repo(&workspace, repo)?;
            let branch = BranchName::parse(name)?;
            match repo {
                Ok(repo) => remove_at(
                    &repo.dir,
                    &branch,
                    &worktree_path(root, &repo.name, &branch),
                ),
                Err(report) => Ok(report),
            }
        }
        [repo, name, rest @ ..] if !repo.starts_with('-') => {
            let from = match rest {
                [] => None,
                [flag, from] if flag == "--from" && !from.starts_with('-') => Some(from.clone()),
                _ => return Err(usage()),
            };
            let branch = BranchName::parse(name)?;
            match git_repo(&workspace, repo)? {
                Ok(repo) => {
                    let path = worktree_path(root, &repo.name, &branch);
                    create_at(&repo.dir, &branch, from, &path)
                }
                Err(report) => Ok(report),
            }
        }
        _ => Err(usage()),
    }
}

/// The git repo named `name`; a no-git repo gives the refusal report.
fn git_repo(workspace: &Workspace, name: &str) -> Result<Result<RepoAt, Report>, HarnessError> {
    let Some(repo) = workspace.repo(name) else {
        let known: Vec<String> = workspace
            .repos()
            .into_iter()
            .map(|repo| repo.name)
            .collect();
        return Err(HarnessError::Usage(format!(
            "no repo named `{name}` in harness/workspace.toml; known: {}\n{USAGE}",
            known.join(", ")
        )));
    };
    if repo.git {
        return Ok(Ok(repo));
    }
    Ok(Err(Report {
        lines: vec![format!(
            "workon: {name} has no git, so it has no worktrees; edit it in place at {} and run \
             `harness verify fast` at the root, which checks the change against the repo's \
             snapshot (design D-4)",
            repo.dir.display()
        )],
        code: ExitCode::Failed,
    }))
}

fn list(workspace: &Workspace) -> Result<Report, HarnessError> {
    let mut lines = Vec::new();
    for repo in workspace.repos() {
        if !repo.git {
            lines.push(format!("{} (no git: edited in place)", repo.name));
            continue;
        }
        for (branch, path) in worktree::named_worktrees(&repo.dir)? {
            lines.push(format!("{} {branch} {}", repo.name, path.display()));
        }
    }
    Ok(Report {
        lines,
        code: ExitCode::Success,
    })
}
