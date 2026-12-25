//! Whether the checkout has version control (design D-4).
//!
//! [`check_root`] is the one rule (ruling R-32, **Proposed**): a harness root that holds `.git`
//! is a git checkout; a root with no git around it has no VCS; a root below another
//! checkout's top has no VCS only when that checkout ignores it or a multi-repo workspace
//! lists it as one of its repos. Any other root below a checkout's top is refused: its files
//! are versioned by the outer repo, whose paths the git steps do not read, and treating it as
//! no-VCS would turn every history check into `SKIP`. `[workspace] vcs = "none"` is refused at
//! a git root for the same reason; `vcs = "git"` keeps the git checkout.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::project::{Project, Vcs};
use crate::exit::HarnessError;

/// The reason every check that needs history gives when the checkout has no version control.
pub const NO_VCS: &str = "no VCS";

/// The version control of the checkout at `root`.
#[must_use]
pub fn of(root: &Path, project: &Project) -> Vcs {
    if is_git(root, project) {
        Vcs::Git
    } else {
        Vcs::None
    }
}

/// The version control of the harness root `root`, whose project file sets `declared`, as the
/// module docs say.
///
/// # Errors
///
/// Returns [`HarnessError::Config`] for `vcs = "none"` at a root that holds `.git`, and for a
/// root inside another checkout that tracks it.
pub fn check_root(root: &Path, declared: Option<Vcs>) -> Result<Vcs, HarnessError> {
    let refuse = |message: String| HarnessError::Config {
        path: root.join("harness").join("project.toml"),
        line: None,
        message,
    };
    if root.join(".git").exists() {
        return match declared {
            Some(Vcs::None) => Err(refuse(
                "`[workspace] vcs = \"none\"` in a git checkout: history checks would skip; \
                 remove the key"
                    .to_owned(),
            )),
            Some(Vcs::Git) | None => Ok(Vcs::Git),
        };
    }
    if declared == Some(Vcs::Git) {
        return Ok(Vcs::Git);
    }
    let here = crate::real_path::canonical(root);
    let has_git = |at: &Path| at.join(".git").symlink_metadata().is_ok();
    if std::env::var_os("GIT_DIR").is_none() && !here.ancestors().any(has_git) {
        return Ok(Vcs::None);
    }
    // First, because one call answers for a folder with no git and for an ignored one.
    if is_unversioned(&here) {
        return Ok(Vcs::None);
    }
    let Some(top) = git_top(root) else {
        return Ok(Vcs::None);
    };
    if crate::real_path::canonical(&top) == here {
        return Ok(Vcs::Git);
    }
    if crate::workspace::enclosing(root).is_some() {
        return Ok(Vcs::None);
    }
    Err(refuse(format!(
        "the harness root sits inside the git checkout {}, which tracks it; run harness from \
         that checkout's top, make this folder a repo of its own, or list it as a repo of a \
         multi-repo workspace (ruling R-32)",
        top.display()
    )))
}

/// The top of the git checkout around `dir`, or `None` when there is none.
fn git_top(dir: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    output.status.success().then(|| {
        PathBuf::from(String::from_utf8_lossy(&output.stdout).trim_end_matches(['\n', '\r']))
    })
}

/// True when no checkout is around the folder `dir`, or when that checkout ignores it.
fn is_unversioned(dir: &Path) -> bool {
    Command::new("git")
        .current_dir(dir)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .args(["check-ignore", "--quiet", "--"])
        .arg(dir)
        .output()
        .is_ok_and(|output| {
            output.status.success()
                || String::from_utf8_lossy(&output.stderr).contains("not a git repository (or any")
        })
}

/// True when the checkout at `root` uses git.
#[must_use]
pub fn is_git(root: &Path, project: &Project) -> bool {
    match project.workspace.vcs {
        Some(Vcs::Git) => true,
        Some(Vcs::None) => false,
        None => root.join(".git").exists(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project::DEFAULTS;
    use crate::fixture::Fixture;

    /// Ruling R-32: a harness root below another checkout's top is refused unless that
    /// checkout ignores it or a workspace lists it as a repo; a root with no git around it,
    /// and an ignored one, have no VCS.
    #[test]
    fn a_root_inside_another_checkout_is_refused_unless_ignored_or_listed() {
        let fixture = Fixture::new("vcs_nested_roots");
        fixture.git_init();
        assert_eq!(check_root(fixture.root(), None).unwrap(), Vcs::Git);
        check_root(fixture.root(), Some(Vcs::None)).unwrap_err();
        fixture.write("tracked/harness/project.toml", "version = 1\n");
        let tracked = fixture.root().join("tracked");
        for declared in [None, Some(Vcs::None)] {
            let error = check_root(&tracked, declared).unwrap_err();
            assert!(error.to_string().contains("R-32"), "{error}");
        }
        Project::load(&tracked).unwrap_err();
        fixture.write(".gitignore", "ignored/\n");
        fixture.write("ignored/harness/project.toml", "version = 1\n");
        let ignored = fixture.root().join("ignored");
        assert_eq!(check_root(&ignored, None).unwrap(), Vcs::None);
        fixture.write(
            "harness/workspace.toml",
            "version = 1\n[[repo]]\npath = \"child\"\n",
        );
        fixture.write("child/harness/project.toml", "version = 1\n");
        let child = fixture.root().join("child");
        assert_eq!(check_root(&child, Some(Vcs::None)).unwrap(), Vcs::None);
    }

    /// The fixture folders sit in this repo's ignored target folder, so they have no VCS.
    #[test]
    fn an_ignored_fixture_folder_has_no_vcs() {
        let fixture = Fixture::new("vcs_plain_folder");
        fixture.write("harness/project.toml", "version = 1\n");
        assert_eq!(check_root(fixture.root(), None).unwrap(), Vcs::None);
    }

    #[test]
    fn git_follows_the_dot_git_entry_and_the_setting() {
        let fixture = Fixture::new("vcs_dot_git");
        assert!(!is_git(fixture.root(), &DEFAULTS));
        fixture.git_init();
        assert!(is_git(fixture.root(), &DEFAULTS));
        let mut project = Project::default();
        project.workspace.vcs = Some(Vcs::None);
        assert!(!is_git(fixture.root(), &project));
    }
}
