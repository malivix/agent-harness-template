//! The multi-repo workspace (design D-4): `harness/workspace.toml` at a root that may have no
//! git, with one `[[repo]]` row per repository.
//!
//! ```toml
//! version = 1
//! [[repo]]
//! path = "repo-a"        # relative to the root
//! name = "a"             # optional; the last path part by default
//! ```
//!
//! The nearest harness root wins: a folder that holds `harness/gates.toml` or
//! `harness/project.toml` below the workspace root is its own project, so `harness verify` inside
//! `repo-a` checks `repo-a` alone. Only at the root itself (or in a folder of the root that is no
//! harness root) does a command run in workspace mode.
//!
//! Each repo inherits the root's standards, skills and policy unless it holds its own copy
//! ([`resolve`]); docs/layouts.md gives the full order.

use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::exit::HarnessError;

/// The workspace file, relative to the root.
pub const FILE: &str = "harness/workspace.toml";

/// The folder of the worktrees `harness workon <repo> <branch>` makes at the root:
/// `<root>/.worktrees/<repo>/<slug>`.
pub const WORKTREES: &str = ".worktrees";

/// The parsed `harness/workspace.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceFile {
    /// Always 1 when given.
    pub version: Option<u32>,
    /// The repositories, in file order.
    #[serde(default, rename = "repo")]
    pub repos: Vec<RepoEntry>,
}

/// One `[[repo]]` row.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoEntry {
    /// The repo folder, relative to the workspace root.
    pub path: String,
    /// The name commands use; the last part of `path` when absent.
    pub name: Option<String>,
}

impl RepoEntry {
    /// The name commands and reports use.
    #[must_use]
    pub fn name(&self) -> String {
        self.name.clone().unwrap_or_else(|| {
            Path::new(&self.path).file_name().map_or_else(
                || self.path.clone(),
                |name| name.to_string_lossy().into_owned(),
            )
        })
    }
}

/// A loaded workspace: its root and its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// The root folder, which holds `harness/workspace.toml`.
    pub root: PathBuf,
    /// The parsed file.
    pub file: WorkspaceFile,
}

/// Where a repository is and whether it uses git.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoAt {
    /// The repo name.
    pub name: String,
    /// The absolute repo folder.
    pub dir: PathBuf,
    /// True when the folder holds `.git`.
    pub git: bool,
}

fn config(path: &Path, message: String) -> HarnessError {
    HarnessError::Config {
        path: path.to_path_buf(),
        line: None,
        message,
    }
}

impl Workspace {
    /// Reads `harness/workspace.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for a bad file: a TOML fault, an unknown key, a version
    /// other than 1, a path that leaves the root or is absolute, or two repos with one name.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        crate::own_paths::check(root)?;
        let path = root.join(FILE);
        let file: WorkspaceFile = crate::config::parse_toml(&crate::config::read(&path)?, &path)?;
        if file.version.is_some_and(|version| version != 1) {
            return Err(config(&path, "`version` must be 1".to_owned()));
        }
        let mut names = std::collections::BTreeSet::new();
        for repo in &file.repos {
            let inside = Path::new(&repo.path)
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
            if repo.path.is_empty() || !inside {
                return Err(config(
                    &path,
                    format!("repo path `{}` must be a folder below the root", repo.path),
                ));
            }
            crate::own_paths::check_link(root, &repo.path)?;
            let name = repo.name();
            if name.contains('/') || !crate::scaffold::lock::is_inside(&name) {
                return Err(config(
                    &path,
                    format!("repo name `{name}` must be one plain folder name"),
                ));
            }
            if !names.insert(name) {
                return Err(config(
                    &path,
                    format!("two repos are named `{}`", repo.name()),
                ));
            }
        }
        Ok(Self {
            root: root.to_path_buf(),
            file,
        })
    }

    /// Every repo, with its folder and whether it uses git.
    #[must_use]
    pub fn repos(&self) -> Vec<RepoAt> {
        self.file
            .repos
            .iter()
            .map(|repo| {
                let dir = self.root.join(&repo.path);
                RepoAt {
                    name: repo.name(),
                    git: dir.join(".git").exists(),
                    dir,
                }
            })
            .collect()
    }

    /// The repo named `name`.
    #[must_use]
    pub fn repo(&self, name: &str) -> Option<RepoAt> {
        self.repos().into_iter().find(|repo| repo.name == name)
    }
}

/// The workspace root that `start` is in, when it runs in workspace mode: the nearest folder at
/// or above `start` that holds `harness/`, when that folder holds [`FILE`]. A nearer harness
/// root (a repo of its own) gives `None`.
#[must_use]
pub fn root_of(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|folder| {
        let config = folder.join("harness");
        if config.join("workspace.toml").is_file() {
            return Some(Some(folder.to_path_buf()));
        }
        let project = config.join("gates.toml").is_file() || config.join("project.toml").is_file();
        project.then_some(None)
    })?
}

/// The nearest folder at or above `start` that holds [`FILE`], even when a repo's own harness
/// folder is nearer. `harness workspace check-edit` uses it: an edit inside a repo still belongs to the
/// workspace around it.
#[must_use]
pub fn outer_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|folder| folder.join(FILE).is_file())
        .map(Path::to_path_buf)
}

/// The workspace whose `[[repo]]` list holds the folder `repo`, searched from the parent of
/// `repo` upward. `None` when no such workspace exists or its file does not load.
#[must_use]
pub fn enclosing(repo: &Path) -> Option<(Workspace, RepoAt)> {
    let wanted = crate::real_path::canonical(repo);
    repo.ancestors().skip(1).find_map(|folder| {
        if !folder.join(FILE).is_file() {
            return None;
        }
        let workspace = Workspace::load(folder).ok()?;
        let found = workspace
            .repos()
            .into_iter()
            .find(|entry| crate::real_path::canonical(&entry.dir) == wanted)?;
        Some((workspace, found))
    })
}

/// Where a harness file of a repo comes from (design D-4 inheritance).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The repo holds its own copy.
    Repo(PathBuf),
    /// The repo inherits the root's copy.
    Root(PathBuf),
    /// Neither holds it.
    Missing,
}

/// The file or folder `relative` (such as `docs/standards` or `harness/policy.toml`) that the
/// repo `repo` of `workspace` uses: its own copy when it has one, else the root's.
#[must_use]
pub fn resolve(workspace: &Workspace, repo: &RepoAt, relative: &str) -> Source {
    let own = repo.dir.join(relative);
    if own.exists() {
        return Source::Repo(own);
    }
    let root = workspace.root.join(relative);
    if root.exists() {
        Source::Root(root)
    } else {
        Source::Missing
    }
}

/// The answer of [`edit_decision`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// The path is not inside a git repo of the workspace, or is in a worktree.
    Allow,
    /// The path is inside the main checkout of the git repo named here.
    Deny(String),
}

/// Whether an agent may edit `path` (absolute, or relative to the root) at the workspace root:
/// edits to a git repo's main checkout are denied, so agents work through
/// `harness workon <repo> <type>/<name>`; a no-git repo is edited in place with the snapshot
/// (design D-4). The policy entry `multi-repo-outside-worktree` names this function.
#[must_use]
pub fn edit_decision(workspace: &Workspace, path: &Path) -> Edit {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace.root.join(path)
    };
    let full = resolved(&full);
    for repo in workspace.repos() {
        if repo.git && full.starts_with(resolved(&repo.dir)) {
            return Edit::Deny(repo.name);
        }
    }
    Edit::Allow
}

/// `path` resolved by the file system as far as it exists, then folded lexically, so a
/// symlinked spelling of a repo path, or a file not yet written, still names the repo. Each
/// existing prefix is resolved before the next part is read, so a `..` after a symlink climbs
/// from the link's target, as the file system does (finding N16).
pub(crate) fn resolved(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            Component::Normal(_) | Component::RootDir | Component::Prefix(_) => {
                out.push(part);
                if std::fs::symlink_metadata(&out).is_ok() {
                    out = crate::real_path::canonical(&out);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    const TWO: &str =
        "version = 1\n[[repo]]\npath = \"repo-a\"\n[[repo]]\npath = \"libs/b\"\nname = \"bee\"\n";

    #[test]
    fn loads_the_repos_and_their_names() {
        let fixture = Fixture::new("workspace_loads");
        fixture.write(FILE, TWO);
        fixture.write("repo-a/.git/HEAD", "ref: refs/heads/main\n");
        let workspace = Workspace::load(fixture.root()).unwrap();
        let repos = workspace.repos();
        assert_eq!(repos[0].name, "repo-a");
        assert!(repos[0].git);
        assert_eq!(repos[1].name, "bee");
        assert!(!repos[1].git);
        assert_eq!(
            workspace.repo("bee").unwrap().dir,
            fixture.root().join("libs/b")
        );
    }

    #[test]
    fn refuses_a_path_outside_the_root_and_a_twice_used_name() {
        let fixture = Fixture::new("workspace_refuses");
        fixture.write(FILE, "[[repo]]\npath = \"../x\"\n");
        let error = Workspace::load(fixture.root()).unwrap_err().to_string();
        assert!(error.contains("below the root"), "{error}");
        fixture.write(FILE, "[[repo]]\npath = \"a\"\n[[repo]]\npath = \"b/a\"\n");
        let twice = Workspace::load(fixture.root()).unwrap_err().to_string();
        assert!(twice.contains("two repos are named `a`"), "{twice}");
        fixture.write(FILE, "[[repo]]\npath = \"a\"\nkind = \"x\"\n");
        Workspace::load(fixture.root()).unwrap_err();
        #[cfg(unix)]
        {
            fixture.git_init();
            fixture.write(FILE, "[[repo]]\npath = \"a\"\n");
            std::os::unix::fs::symlink("/", fixture.root().join("a")).unwrap();
            Workspace::load(fixture.root()).unwrap();
            fixture.git(&["add", "a"]);
            Workspace::load(fixture.root()).unwrap_err();
            fixture.git(&["rm", "--quiet", "--force", "a"]);
        }
        for name in ["/outside/abs", "../../x", "x/y", ".git", ""] {
            fixture.write(
                FILE,
                &format!("[[repo]]\npath = \"a\"\nname = \"{name}\"\n"),
            );
            let named = Workspace::load(fixture.root()).unwrap_err().to_string();
            assert!(named.contains("one plain folder name"), "{named}");
        }
    }

    #[test]
    fn nearest_harness_root_wins() {
        let fixture = Fixture::new("workspace_root_of");
        fixture.write(FILE, TWO);
        fixture.write("repo-a/harness/gates.toml", "version = 1\n");
        fixture.write("repo-a/src/x.py", "");
        fixture.write("notes/a.md", "");
        let root = fixture.root();
        assert_eq!(root_of(root), Some(root.to_path_buf()));
        assert_eq!(root_of(&root.join("notes")), Some(root.to_path_buf()));
        assert_eq!(root_of(&root.join("repo-a/src")), None);
        let (workspace, repo) = enclosing(&root.join("repo-a")).unwrap();
        assert_eq!(workspace.root, root);
        assert_eq!(repo.name, "repo-a");
    }

    #[test]
    fn repo_copy_overrides_the_root_copy() {
        let fixture = Fixture::new("workspace_resolve");
        fixture.write(FILE, TWO);
        fixture.write("harness/policy.toml", "version = 1\n");
        fixture.write("docs/standards/code.md", "");
        fixture.write("repo-a/docs/standards/code.md", "");
        let workspace = Workspace::load(fixture.root()).unwrap();
        let a = workspace.repo("repo-a").unwrap();
        assert_eq!(
            resolve(&workspace, &a, "docs/standards"),
            Source::Repo(a.dir.join("docs/standards"))
        );
        assert_eq!(
            resolve(&workspace, &a, "harness/policy.toml"),
            Source::Root(fixture.root().join("harness/policy.toml"))
        );
        assert_eq!(resolve(&workspace, &a, ".agents/skills"), Source::Missing);
    }

    #[test]
    fn edits_in_a_git_main_checkout_are_denied() {
        let fixture = Fixture::new("workspace_edit_decision");
        fixture.write(FILE, TWO);
        fixture.write("repo-a/.git/HEAD", "ref: refs/heads/main\n");
        let workspace = Workspace::load(fixture.root()).unwrap();
        let deny = Edit::Deny("repo-a".to_owned());
        assert_eq!(
            edit_decision(&workspace, Path::new("repo-a/src/x.py")),
            deny
        );
        assert_eq!(
            edit_decision(&workspace, &fixture.root().join("repo-a/./src/../x.py")),
            deny
        );
        assert_eq!(
            edit_decision(&workspace, Path::new(".worktrees/repo-a/feat-x/src/x.py")),
            Edit::Allow
        );
        assert_eq!(
            edit_decision(&workspace, Path::new("libs/b/run.sh")),
            Edit::Allow
        );
        assert_eq!(
            edit_decision(&workspace, Path::new("notes.md")),
            Edit::Allow
        );
        assert_eq!(
            edit_decision(&workspace, Path::new("repo-a-notes/x.md")),
            Edit::Allow
        );
    }

    /// Finding N16: a `..` after a symlink climbs from the link's target, as the file system
    /// does, not from the link's own folder.
    #[cfg(unix)]
    #[test]
    fn a_parent_step_after_a_symlink_climbs_from_its_target() {
        let fixture = Fixture::new("workspace_symlink_parent");
        fixture.write(FILE, "version = 1\n[[repo]]\npath = \"repo-a\"\n");
        fixture.write("repo-a/.git/HEAD", "ref: refs/heads/main\n");
        fixture.write("repo-a/src/x.py", "");
        let root = fixture.root();
        std::os::unix::fs::symlink(root.join("repo-a/src"), root.join("link")).unwrap();
        let workspace = Workspace::load(root).unwrap();
        assert_eq!(
            edit_decision(&workspace, Path::new("link/../new.py")),
            Edit::Deny("repo-a".to_owned())
        );
        assert_eq!(
            edit_decision(&workspace, Path::new("repo-a/../notes.md")),
            Edit::Allow
        );
    }
}
