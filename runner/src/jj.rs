//! jj (Jujutsu) in a colocated repository, where `.jj` stands beside `.git` (R-381, R-387).
//!
//! jj stores ordinary Git commits, so the runner reads history from Git. This module asks jj
//! only for what Git cannot do: the workspaces and the bookmark of the current work.

use std::path::Path;
use std::process::Command;

use crate::branch::BranchName;
use crate::exit::HarnessError;
use crate::git::{self, worktree};

/// What jj answers. The inner `Err` says why it refused.
type Answer<T> = Result<Result<T, String>, HarnessError>;

/// Whether `root` is the folder of a jj workspace. A branch can bring a `.jj` folder of its
/// own that sends jj to another repository, so one that Git tracks does not count.
pub(crate) fn is_workspace(root: &Path) -> bool {
    root.join(".jj").is_dir() && !git::tracks_jj(root)
}

/// The warning for a plain Git worktree of a jj repository, as some clients make them.
pub(crate) fn warning(root: &Path) -> Option<String> {
    // `.git` is a file in a worktree only. It names the folder that names the shared `.git`.
    let link = std::fs::read_to_string(root.join(".git")).ok()?;
    let own = root.join(link.strip_prefix("gitdir: ")?.trim_end());
    let shared = own.join(
        std::fs::read_to_string(own.join("commondir"))
            .ok()?
            .trim_end(),
    );
    let main = shared.canonicalize().ok()?.parent()?.join(".jj");
    (main.is_dir() && !root.join(".jj").exists()).then(|| {
        "warning: use git in this folder, not jj: it is a plain Git worktree, so jj would work \
         on the main checkout"
            .to_owned()
    })
}

/// Runs jj in `root`. Returns what it printed on stdout and on stderr.
fn run(root: &Path, args: &[&str]) -> Answer<(String, String)> {
    let done = Command::new("jj")
        .args(["--no-pager", "--color=never", "--quiet"])
        // The update of a stale folder can take unsaved files out of it.
        .arg("--config=snapshot.auto-update-stale=false")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| HarnessError::Environment {
            what: format!("this is a jj repository and jj did not run: {error}"),
            install: "install jj 0.48.0 or later, or use git after you move .jj away".to_owned(),
        })?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
    let said = text(&done.stderr);
    Ok(if done.status.success() {
        Ok((text(&done.stdout), said))
    } else {
        let lines: Vec<&str> = said.lines().collect();
        Err(format!("jj refused: {}", lines.join(" ")))
    })
}

/// Checks that jj runs, before Git removes a folder that jj must forget afterwards.
pub(crate) fn answers(root: &Path) -> Answer<()> {
    Ok(run(root, &["workspace", "list", "--ignore-working-copy"])?.map(drop))
}

/// The bookmark that stands for the current branch: that of the task folder, else the nearest
/// at or before `@`. `None` when there is none or jj does not run, as for a detached `HEAD`.
pub(crate) fn bookmark(root: &Path) -> Option<String> {
    let own = task_of(root).filter(|name| worktree::branch_exists(root, name).unwrap_or(false));
    if own.is_some() {
        return own;
    }
    let nearest = ["log", "--no-graph", "-r", "heads(::@ & bookmarks())"];
    let names = r#"local_bookmarks.map(|b| b.name()).join("\n") ++ "\n""#;
    let flags = ["--ignore-working-copy", "-T", names];
    let (found, _) = run(root, &[&nearest[..], &flags].concat()).ok()?.ok()?;
    // jj puts quotes around a name that its revsets cannot read bare.
    let name = found.lines().next()?.trim_matches('"');
    (!name.is_empty()).then(|| name.to_owned())
}

/// The branch that `workon` made the folder `root` for, by its place and its name.
fn task_of(root: &Path) -> Option<String> {
    // `.worktrees/<slug>`, or `.worktrees/<repo>/<slug>` in a workspace of repositories.
    let mut above = root.ancestors().skip(1).take(2);
    above.find(|dir| dir.ends_with(crate::workspace::WORKTREES))?;
    let (kind, name) = root.file_name()?.to_str()?.split_once('-')?;
    let branch = BranchName::parse(&format!("{kind}/{name}")).ok()?;
    Some(branch.full())
}

/// The workspace name of a task folder.
fn workspace_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Whether [`add`] makes the bookmark or moves the one that a removed workspace left.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bookmark {
    New,
    Kept,
}

/// Makes the workspace `path` with a new change on `start`, and puts the bookmark `name` on
/// that change, so that the first `jj commit` keeps it.
pub(crate) fn add(
    root: &Path,
    (name, bookmark): (&str, Bookmark),
    path: &Path,
    start: &str,
) -> Answer<()> {
    let parent = path.parent().unwrap_or(root);
    if let Err(error) = std::fs::create_dir_all(parent) {
        return Ok(Err(format!("cannot make {}: {error}", parent.display())));
    }
    // jj knows no name such as `origin/main`, but it knows each commit of Git.
    let commit = git::commit_of(root, start)?;
    let from = format!("--revision={}", commit.as_deref().unwrap_or(start));
    let slug = format!("--name={}", workspace_of(path));
    let place = path.to_string_lossy();
    let make = ["workspace", "add", "--colocate", &from, &slug, "--", &place];
    if let Err(text) = run(root, &make)? {
        return Ok(Err(text));
    }
    // The quotes let jj read each character that a name can have.
    let quoted = format!("\"{name}\"");
    let (put, to) = match bookmark {
        Bookmark::New => ("create", "--revision=@"),
        Bookmark::Kept => ("move", "--to=@"),
    };
    let mut marked = run(path, &["bookmark", put, &quoted, to])?;
    // jj only warns when Git cannot hold the name, as `feat/a` beside a branch `feat`.
    if let Ok((_, said)) = &marked
        && !worktree::branch_exists(root, name)?
    {
        drop(run(path, &["bookmark", "forget", &quoted])?);
        marked = Err(format!(
            "git cannot hold the branch {name}; pick another name. {said}"
        ));
    }
    if marked.is_err() {
        drop(worktree::remove(root, path)?);
        drop(forget(root, path)?);
    }
    Ok(marked.map(drop))
}

/// Makes jj forget the workspace of `path`, whose folder Git removed. Its bookmark stays.
///
/// `jj workspace remove` would also run `git worktree prune`, which forgets each other worktree
/// whose folder is out of sight, such as on a disk that is not mounted.
pub(crate) fn forget(root: &Path, path: &Path) -> Answer<()> {
    // The files of `root` do not matter here, and jj refuses where they are stale.
    let forget = ["workspace", "forget", "--ignore-working-copy"];
    Ok(run(root, &[&forget[..], &[&workspace_of(path)]].concat())?.map(drop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_folder_has_its_place_and_its_name_from_workon() {
        for (path, task) in [
            ("/repo/.worktrees/feat-a", Some("feat/a")),
            (
                "/many/.worktrees/api/fix-odd-.name--",
                Some("fix/odd-.name--"),
            ),
            ("/repo/.worktrees/review", None),
            ("/repo/.worktrees/main-work", None),
            ("/home/feat-a", None),
        ] {
            assert_eq!(task_of(Path::new(path)).as_deref(), task, "{path}");
        }
    }
}
