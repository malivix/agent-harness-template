//! A local staged check needs the same input for planning and execution.
//! Use the installed dependencies in a matching checkout. Isolate other edits.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{
    HarnessError, Index, command, git_output, neutral_flags, origin_head, reserve_checkout,
};

#[derive(Debug)]
pub(crate) struct Snapshot {
    private: Option<PathBuf>,
    tree: String,
    head: Option<String>,
}

fn fault(action: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot {action} for `--staged`"),
        install: "check the Git index and temporary folder, then retry".to_owned(),
    }
}

fn execute(cmd: &mut Command, args: &[&str]) -> Result<String, HarnessError> {
    let output = git_output(
        cmd.env("GIT_CONFIG_GLOBAL", super::NULL_DEVICE)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(neutral_flags())
            .args(args),
    )?;
    if !output.status.success() {
        return Err(fault("prepare the Git tree"));
    }
    String::from_utf8(output.stdout).map_err(|_encoding| fault("read Git paths as UTF-8"))
}

fn tree_id(root: &Path, index: Index) -> Result<String, HarnessError> {
    let tree = execute(&mut command(root, index), &["write-tree"])?;
    Ok(tree.trim_end().to_owned())
}

/// Only ordinary cached entries (`H`) may reuse the checkout. Other tags
/// include modified, untracked, assume-unchanged and skip-worktree paths.
/// Ignored build output is available to programs, as in a local run.
fn matches_index(root: &Path, index: Index) -> Result<bool, HarnessError> {
    let mut git = command(root, index);
    // Compare the executable bit and symlink type even when this repository
    // normally ignores a mode change on the local filesystem.
    #[cfg(unix)]
    git.args(["-c", "core.filemode=true", "-c", "core.symlinks=true"]);
    let output = git_output(git.args([
        "-c",
        "core.fsmonitor=false",
        "ls-files",
        "-v",
        "-z",
        "--cached",
        "--modified",
        "--others",
        "--exclude-standard",
    ]))?;
    if !output.status.success() {
        return Err(fault("compare the working files"));
    }
    if output
        .stdout
        .split(|byte| *byte == 0)
        .any(|entry| !entry.is_empty() && !entry.starts_with(b"H "))
    {
        return Ok(false);
    }
    // A staged deletion is no longer tracked. An ignore rule can hide the
    // remaining working copy, including a dangling symlink, from ls-files.
    let removed = execute(
        &mut command(root, index),
        &[
            "diff",
            "--cached",
            "--no-renames",
            "--diff-filter=D",
            "--name-only",
            "-z",
            "--",
        ],
    )?;
    Ok(super::paths(&removed).all(|path| {
        std::fs::symlink_metadata(root.join(path))
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    }))
}

/// Git can hold index.lock while it calls the hook with a temporary index.
/// Compare the normal index without asking Git to lock or write it.
fn same_index(root: &Path, tree: &str) -> Result<bool, HarnessError> {
    let output = super::run(
        root,
        &[
            "diff-index",
            "--cached",
            "--quiet",
            "--ignore-submodules=none",
            tree,
            "--",
        ],
    )?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(fault("compare the Git indexes")),
    }
}

impl Snapshot {
    pub(crate) fn new(source: &Path) -> Result<Self, HarnessError> {
        let head = super::commit_of(source, "HEAD")?;
        let tree = tree_id(source, Index::Keep)?;
        if same_index(source, &tree)? && matches_index(source, Index::Keep)? {
            return Ok(Self {
                private: None,
                head,
                tree,
            });
        }
        let temp = std::env::temp_dir()
            .canonicalize()
            .map_err(|_error| fault("resolve the temporary folder"))?;
        if temp.starts_with(source) {
            return Err(fault("isolate the checkout"));
        }
        let path = reserve_checkout(&temp.join("harness-staged"))
            .map_err(|_error| fault("reserve the checkout"))?;
        let copy = Self {
            private: Some(path),
            head,
            tree,
        };
        copy.populate(source, copy.root(source))?;
        Ok(copy)
    }

    fn populate(&self, source: &Path, root: &Path) -> Result<(), HarnessError> {
        // Git 2.39 needs a hint for an unborn branch with no advertised object IDs.
        let hash = match self.tree.len() {
            40 => "sha1",
            64 => "sha256",
            _ => return Err(fault("identify the Git object format")),
        };
        let git = |args: &[&str]| {
            execute(
                command(root, Index::Drop).env("GIT_DEFAULT_HASH", hash),
                args,
            )
        };
        // Keep local and remote refs distinct. A normal clone invents origin/HEAD
        // from the current branch and can make a first run trust the wrong gates.
        git(&[
            "clone",
            "--local",
            "--mirror",
            "--shared",
            "--template=",
            "--",
            super::path_arg(source)?,
            ".git",
        ])?;
        git(&["config", "--file", ".git/config", "core.bare", "false"])?;
        git(&[
            "config",
            "--file",
            ".git/config",
            "--remove-section",
            "remote.origin",
        ])?;
        if let Some(name) = origin_head(source)? {
            git(&[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                &format!("refs/remotes/origin/{name}"),
            ])?;
        }
        git(&["read-tree", "--reset", "-u", &self.tree])?;
        Ok(())
    }

    /// Recheck both the caller's tree and the files the commands used. Do not
    /// credit a clean result to a different commit or a newly staged change.
    pub(crate) fn unchanged(&self, source: &Path) -> Result<bool, HarnessError> {
        if self.head != super::commit_of(source, "HEAD")?
            || self.tree != tree_id(source, Index::Keep)?
        {
            return Ok(false);
        }
        let Some(root) = &self.private else {
            return Ok(same_index(source, &self.tree)? && matches_index(source, Index::Keep)?);
        };
        Ok(self.head == super::commit_of(root, "HEAD")?
            && self.tree == tree_id(root, Index::Drop)?
            && matches_index(root, Index::Drop)?)
    }

    pub(crate) fn root<'a>(&'a self, source: &'a Path) -> &'a Path {
        self.private.as_deref().unwrap_or(source)
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        if let Some(path) = &self.private {
            let _removed = std::fs::remove_dir_all(path);
        }
    }
}
