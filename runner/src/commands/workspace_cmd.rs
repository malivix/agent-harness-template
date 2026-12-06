//! `harness workspace list | check-edit <path>` at a multi-repo workspace root (design D-4).
//!
//! - `list` prints each repo, whether it uses git, and where its policy, standards and skills
//!   come from (its own copy, or the root's: docs/layouts.md, resolution order).
//! - `check-edit <path>` answers the policy rule `multi-repo-outside-worktree`: exit 0 when an
//!   agent may edit the path, exit 1 with the reason when the path is inside a git repo's main
//!   checkout. The policy hook calls it; it reads no payload itself.

use std::path::Path;

use super::Report;
use crate::exit::{ExitCode, HarnessError};
use crate::workspace::{self, Edit, Source, Workspace};

const USAGE: &str = "usage: harness workspace list | check-edit <path> (at a workspace root)";

/// The files and folders a repo may inherit from the root.
pub(super) const INHERITED: &[&str] = &[
    "harness/policy.toml",
    "docs/standards",
    ".agents/skills",
    "AGENTS.md",
];

fn root() -> Result<std::path::PathBuf, HarnessError> {
    std::env::current_dir()
        .ok()
        .and_then(|here| workspace::root_of(&here))
        .ok_or_else(|| {
            HarnessError::Usage(format!(
                "no harness/workspace.toml at or above this folder\n{USAGE}"
            ))
        })
}

/// Runs the command.
pub(super) fn run(args: &[String]) -> Result<Report, HarnessError> {
    match args {
        [verb] if verb == "list" => Ok(list(&Workspace::load(&root()?)?)),
        [verb, path] if verb == "check-edit" => {
            // From any folder of the workspace, a repo's own included; a relative path is
            // relative to this folder, as an edit tool means it.
            let here = std::env::current_dir().map_err(|error| {
                HarnessError::Usage(format!("cannot read the current folder: {error}"))
            })?;
            let found = workspace::outer_root(&here).ok_or_else(|| {
                HarnessError::Usage(format!(
                    "no harness/workspace.toml at or above this folder\n{USAGE}"
                ))
            })?;
            Ok(check_edit(&Workspace::load(&found)?, &here.join(path)))
        }
        _ => Err(HarnessError::Usage(USAGE.to_owned())),
    }
}

fn list(loaded: &Workspace) -> Report {
    let mut lines = Vec::new();
    for repo in loaded.repos() {
        let vcs = if repo.git { "git" } else { "no git" };
        lines.push(format!("{} ({vcs}) {}", repo.name, repo.dir.display()));
        for item in INHERITED {
            let from = match workspace::resolve(loaded, &repo, item) {
                Source::Repo(_) => "repo",
                Source::Root(_) => "root",
                Source::Missing => "none",
            };
            lines.push(format!("  {item}: {from}"));
        }
    }
    Report {
        lines,
        code: ExitCode::Success,
    }
}

fn check_edit(loaded: &Workspace, path: &Path) -> Report {
    match workspace::edit_decision(loaded, path) {
        Edit::Allow => Report {
            lines: vec![format!("allow: {}", path.display())],
            code: ExitCode::Success,
        },
        Edit::Deny(repo) => Report {
            lines: vec![format!(
                "deny: {} is in the main checkout of {repo}; run `harness workon {repo} \
                 <type>/<name>` and edit in the worktree (policy multi-repo-outside-worktree)",
                path.display()
            )],
            code: ExitCode::Failed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn list_shows_inheritance_and_check_edit_denies_main_checkouts() {
        let fixture = Fixture::new("workspace_cmd");
        fixture.write(
            workspace::FILE,
            "[[repo]]\npath = \"a\"\n[[repo]]\npath = \"b\"\n",
        );
        fixture.write("a/.git/HEAD", "ref: refs/heads/main\n");
        fixture.write("a/docs/standards/x.md", "");
        fixture.write("docs/standards/x.md", "");
        fixture.write("harness/policy.toml", "");
        let loaded = Workspace::load(fixture.root()).unwrap();
        let lines = list(&loaded).lines;
        assert!(lines[0].starts_with("a (git) "), "{lines:?}");
        assert_eq!(lines[1], "  harness/policy.toml: root");
        assert_eq!(lines[2], "  docs/standards: repo");
        assert_eq!(lines[3], "  .agents/skills: none");
        assert!(lines[5].starts_with("b (no git) "), "{lines:?}");
        assert_eq!(lines[7], "  docs/standards: root");
        assert_eq!(
            check_edit(&loaded, Path::new("a/src/x.py")).code,
            ExitCode::Failed
        );
        assert_eq!(
            check_edit(&loaded, Path::new("b/src/x.py")).code,
            ExitCode::Success
        );
        assert_eq!(
            check_edit(&loaded, Path::new(".worktrees/a/feat-x/src/x.py")).code,
            ExitCode::Success
        );
    }

    /// The policy hook sends the absolute path of the edited file, from any folder of the
    /// workspace, so a repo's own harness folder must not hide the workspace.
    #[test]
    fn check_edit_finds_the_workspace_from_inside_a_repo() {
        let fixture = Fixture::new("workspace_cmd_inside");
        fixture.write(workspace::FILE, "[[repo]]\npath = \"a\"\n");
        fixture.write("a/.git/HEAD", "ref: refs/heads/main\n");
        fixture.write("a/harness/project.toml", "version = 1\n");
        fixture.write("a/src/x.py", "");
        let inside = fixture.root().join("a/src");
        let found = workspace::outer_root(&inside).unwrap();
        assert_eq!(
            crate::real_path::canonical(&found),
            crate::real_path::canonical(fixture.root())
        );
        let loaded = Workspace::load(&found).unwrap();
        assert_eq!(
            check_edit(&loaded, &inside.join("x.py")).code,
            ExitCode::Failed
        );
        assert_eq!(
            check_edit(&loaded, &inside.join("new/y.py")).code,
            ExitCode::Failed
        );
    }

    #[cfg(unix)]
    #[test]
    fn check_edit_sees_through_a_symlinked_root() {
        let fixture = Fixture::new("workspace_cmd_link");
        fixture.write("ws/harness/workspace.toml", "[[repo]]\npath = \"a\"\n");
        fixture.write("ws/a/.git/HEAD", "ref: refs/heads/main\n");
        fixture.write("ws/a/src/x.py", "");
        let link = fixture.root().join("link");
        std::os::unix::fs::symlink(fixture.root().join("ws"), &link).unwrap();
        let loaded = Workspace::load(&fixture.root().join("ws")).unwrap();
        assert_eq!(
            check_edit(&loaded, &link.join("a/src/x.py")).code,
            ExitCode::Failed
        );
    }
}
