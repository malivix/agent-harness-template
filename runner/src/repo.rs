//! Finds the checkouts of the repository. The pinned tools and the hook state live in the main
//! checkout. Checks and the config loaders read the current checkout.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::exit::HarnessError;

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "run harness inside a git checkout with git on PATH".to_owned(),
    }
}

/// The root of the main checkout, the parent of the shared `.git` folder.
///
/// A linked worktree answers with the checkout it was made from.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git is missing, the command fails, or the answer
/// has no parent folder.
pub fn main_checkout() -> Result<PathBuf, HarnessError> {
    if let Some(root) = no_vcs_root(&current_dir()?) {
        crate::own_paths::check(&root)?;
        return Ok(root);
    }
    let root = crate::git::main_checkout_of(Path::new("."))?;
    crate::own_paths::check(&root)?;
    Ok(root)
}

fn current_dir() -> Result<PathBuf, HarnessError> {
    std::env::current_dir()
        .map_err(|error| environment(format!("cannot read the current folder: {error}")))
}

/// The nearest folder at or above `start` that holds `harness/gates.toml` or
/// `harness/project.toml`.
#[must_use]
pub fn harness_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|folder| {
        let config = folder.join("harness");
        (config.join("gates.toml").is_file() || config.join("project.toml").is_file())
            .then(|| folder.to_path_buf())
    })
}

/// The root of a project that has no git of its own, seen from `start`: the nearest harness
/// root ([`harness_root`]) when [`crate::vcs::check_root`] finds no VCS there, such as a fixture
/// folder that another repository ignores. `[workspace] vcs = "git"` in its project file keeps
/// the git checkout. `None` for a git project, and for a root that `check_root` refuses.
#[must_use]
pub fn no_vcs_root(start: &Path) -> Option<PathBuf> {
    checked_no_vcs_root(start).ok().flatten()
}

/// [`no_vcs_root`], with the config error of a refused root.
fn checked_no_vcs_root(start: &Path) -> Result<Option<PathBuf>, HarnessError> {
    let Some(found) = harness_root(start) else {
        return Ok(None);
    };
    // The load quotes a value that it cannot read.
    crate::own_paths::check_link(&found, crate::config::project::FILE)?;
    let vcs = match crate::config::project::Project::load_present(&found)? {
        Some((_, vcs)) => vcs,
        None => crate::vcs::check_root(&found, None)?,
    };
    Ok((vcs == crate::config::project::Vcs::None).then_some(found))
}

/// The root of the current checkout, from `git rev-parse --show-toplevel`.
///
/// In a linked worktree this is the worktree, not the main checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git is missing or the folder is not in a checkout.
pub fn toplevel() -> Result<PathBuf, HarnessError> {
    let here = current_dir()?;
    if let Some(root) = checked_no_vcs_root(&here)? {
        crate::own_paths::check(&root)?;
        return Ok(root);
    }
    let root = git_toplevel(&here)?;
    crate::own_paths::check(&root)?;
    Ok(root)
}

/// `git rev-parse --show-toplevel` run in `start`. The same call gives the shared `.git` folder.
fn git_toplevel(start: &Path) -> Result<PathBuf, HarnessError> {
    let output = Command::new("git")
        .current_dir(start)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["rev-parse", "--show-toplevel"])
        .args(["--path-format=absolute", "--git-common-dir"])
        .output()
        .map_err(|error| environment(format!("git did not run: {error}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(environment(format!(
            "git rev-parse failed: {}",
            stderr.trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let (Some(top), Some(common), None) = (lines.next(), lines.next(), lines.next()) else {
        return Err(environment(
            "git rev-parse gave no single path: a folder name holds a line break".to_owned(),
        ));
    };
    let top = PathBuf::from(top);
    // The other calls do not read `GIT_DIR`, which can name another repository.
    if std::env::var_os("GIT_DIR").is_none() {
        crate::git::remember_common_dir(&top, common);
    }
    Ok(top)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// The load of the project file quotes a value that it cannot read.
    #[test]
    fn a_project_file_behind_a_tracked_link_is_not_quoted() {
        let outside = Fixture::new("repo_quote_outside");
        outside.write("private.toml", "version = \"SECRET\"\n");
        let fixture = Fixture::new("repo_quote");
        fixture.git_init();
        fixture.write("harness/other", "");
        let link = fixture.root().join("harness/project.toml");
        std::os::unix::fs::symlink(outside.root().join("private.toml"), link).unwrap();
        let load = || checked_no_vcs_root(fixture.root()).unwrap_err().to_string();
        assert!(load().contains("SECRET"), "{}", load());
        fixture.git(&["add", "--force", "harness"]);
        assert!(load().contains("leads out"), "{}", load());
        assert!(!load().contains("SECRET"), "{}", load());
    }
}
