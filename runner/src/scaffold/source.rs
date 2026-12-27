//! The template source: a folder with `VERSION`, `template/`, `packs/`, `migrations/` and
//! `harness-template.toml`. `--from` wins, then the variable [`ENV`], then the folder this
//! runner was built from.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::exit::HarnessError;

/// The variable that names the template folder.
pub const ENV: &str = "HARNESS_TEMPLATE_DIR";

/// A template source folder and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The folder.
    pub dir: PathBuf,
    /// The text of its `VERSION` file, trimmed.
    pub version: String,
}

impl Source {
    /// The URL of the source's `origin` git remote, the repo the generated CI installs the
    /// pinned runner from (`[harness] template_repo`, S13). Empty unless the source folder is
    /// the top of its own git checkout and the URL is a plain `https://` URL ([`public_url`]),
    /// since the value is committed into `harness/project.toml` and the CI workflow.
    #[must_use]
    pub fn origin_url(&self) -> String {
        let own_top = self
            .git(&["rev-parse", "--show-toplevel"])
            .is_some_and(|top| {
                crate::real_path::canonical(Path::new(&top))
                    == crate::real_path::canonical(&self.dir)
            });
        if !own_top {
            return String::new();
        }
        self.git(&["remote", "get-url", "origin"])
            .and_then(|url| public_url(&url))
            .unwrap_or_default()
    }

    /// The checked-out commit, the one CI installs the runner from (`[harness] runner_rev`).
    /// `None` when [`Self::origin_url`] is empty or no branch of `origin` holds the commit, as
    /// CI could not fetch it.
    #[must_use]
    pub fn published_commit(&self) -> Option<String> {
        Some(self.origin().1).filter(|commit| !commit.is_empty())
    }

    /// [`Self::origin_url`] and [`Self::published_commit`], with one lookup of the URL. Each is
    /// empty when there is none.
    #[must_use]
    pub fn origin(&self) -> (String, String) {
        // The folder that this runner was built from is asked once.
        static BUILT_IN: OnceLock<(String, String)> = OnceLock::new();
        if self.dir == built_in() {
            return BUILT_IN.get_or_init(|| self.ask_origin()).clone();
        }
        self.ask_origin()
    }

    fn ask_origin(&self) -> (String, String) {
        let url = self.origin_url();
        let commit = (!url.is_empty()).then(|| self.commit_on_origin());
        (url, commit.flatten().unwrap_or_default())
    }

    fn commit_on_origin(&self) -> Option<String> {
        // The default branch when the clone names it: CI loses a commit of a branch that is
        // squashed and deleted.
        let default = "refs/remotes/origin/HEAD";
        let refs = match self.git(&["rev-parse", "--verify", "--quiet", default]) {
            Some(_) => default,
            None => "refs/remotes/origin/",
        };
        let branches = self.git(&[
            "for-each-ref",
            "--contains=HEAD",
            "--format=%(refname)",
            refs,
        ])?;
        if branches.is_empty() {
            return None;
        }
        self.git(&["rev-parse", "HEAD"])
    }

    /// The output of `git args` in the source folder, or `None` when it fails.
    fn git(&self, args: &[&str]) -> Option<String> {
        own_repo(&mut std::process::Command::new("git"))
            .current_dir(&self.dir)
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .args(args)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    /// `template/` under the source.
    #[must_use]
    pub fn template(&self) -> PathBuf {
        self.dir.join("template")
    }

    /// `packs/` under the source.
    #[must_use]
    pub fn packs(&self) -> PathBuf {
        self.dir.join("packs")
    }
}

/// Drops the variables a git hook or `git rebase --exec` sets, which would point a git command
/// in another folder at the hook's repo.
pub fn own_repo(command: &mut std::process::Command) -> &mut std::process::Command {
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_NAMESPACE",
        "GIT_PREFIX",
    ] {
        command.env_remove(name);
    }
    command
}

/// The folder the runner was built from: the parent of the crate folder.
#[must_use]
pub fn built_in() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// `url` when it is a plain `https://` URL with a host and no user info, else `None`: an SSH
/// or local remote cannot be cloned on a CI runner, and a URL with
/// a token must never be committed.
#[must_use]
pub fn public_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split('/').next().unwrap_or_default();
    let clean = !authority.is_empty()
        && !authority.contains('@')
        && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    clean.then(|| url.to_owned())
}

/// The source `from` names, else the one [`ENV`] names, else [`built_in`].
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] when the chosen folder has no `VERSION` or `template/`.
pub fn resolve(from: Option<&Path>) -> Result<Source, HarnessError> {
    let dir = match from {
        Some(dir) => dir.to_path_buf(),
        None => std::env::var_os(ENV).map_or_else(built_in, PathBuf::from),
    };
    open(&dir)
}

/// The source at `dir`.
///
/// # Errors
///
/// Returns [`HarnessError::Usage`] when `dir` has no `VERSION` or `template/`.
pub fn open(dir: &Path) -> Result<Source, HarnessError> {
    let version = std::fs::read_to_string(dir.join("VERSION"))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    match version {
        Some(version) if dir.join("template").is_dir() => Ok(Source {
            dir: dir.to_path_buf(),
            version,
        }),
        _ => Err(HarnessError::Usage(format!(
            "{} is not a template folder: it needs VERSION and template/; pass --from <dir> or \
             set {ENV}",
            dir.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_source_is_this_repository() {
        let source = open(&built_in()).unwrap();
        assert_eq!(source.version, include_str!("../../../VERSION").trim());
        assert!(source.packs().join("rust/pack.toml").is_file());
    }

    #[test]
    fn a_folder_without_version_is_a_usage_error() {
        let error = open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap_err();
        assert!(matches!(error, HarnessError::Usage(_)), "{error}");
    }

    /// Only a plain `https://` URL may be committed as `[harness] template_repo`.
    #[test]
    fn only_a_plain_https_url_is_a_template_repo() {
        let url = "https://example.test/org/agent-harness-template.git";
        assert_eq!(public_url(url).as_deref(), Some(url));
        for bad in [
            "git@example.test:org/t.git",
            "ssh://git@example.test/org/t",
            "/home/me/src/t",
            "https://user:token@example.test/org/t",
            "https://x-access-token@example.test/org/t",
            "https:///no-host",
            "https://example.test/a b",
        ] {
            assert_eq!(public_url(bad), None, "{bad}");
        }
    }

    /// A source folder inside another checkout is not that checkout's top, so the enclosing
    /// repo's remote is never taken for the template's.
    #[test]
    fn a_source_below_another_checkout_has_no_origin() {
        let fixture = crate::fixture::Fixture::new("source_origin_of_a_sub_folder");
        fixture.git_init();
        fixture.git(&[
            "remote",
            "add",
            "origin",
            "https://example.test/org/agent-harness-template",
        ]);
        let top = Source {
            dir: fixture.root().to_path_buf(),
            version: "0.1.0".to_owned(),
        };
        assert_eq!(
            top.origin_url(),
            "https://example.test/org/agent-harness-template"
        );
        fixture.write("sub/VERSION", "0.1.0\n");
        let sub = Source {
            dir: fixture.root().join("sub"),
            version: "0.1.0".to_owned(),
        };
        assert_eq!(sub.origin_url(), "");
    }

    /// CI can install only a commit that `origin` holds.
    #[test]
    fn only_a_commit_on_origin_is_published() {
        let fixture = crate::fixture::Fixture::new("source_published_commit");
        fixture.write("VERSION", "0.1.0\n");
        fixture.git_init();
        fixture.commit("base");
        let url = "https://example.test/org/agent-harness-template";
        fixture.git(&["remote", "add", "origin", url]);
        let source = Source {
            dir: fixture.root().to_path_buf(),
            version: "0.1.0".to_owned(),
        };
        assert_eq!(source.published_commit(), None, "not pushed");
        fixture.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let head = source.git(&["rev-parse", "HEAD"]);
        assert!(head.is_some());
        assert_eq!(source.published_commit(), head);
        fixture.write("VERSION", "0.2.0\n");
        fixture.commit("local only");
        assert_eq!(source.published_commit(), None, "ahead of origin");
        fixture.git(&["update-ref", "refs/remotes/origin/feat/x", "HEAD"]);
        assert!(source.published_commit().is_some(), "no origin/HEAD");
        let main = "refs/remotes/origin/main";
        fixture.git(&["symbolic-ref", "refs/remotes/origin/HEAD", main]);
        assert_eq!(source.published_commit(), None, "not on the default branch");
    }
}
