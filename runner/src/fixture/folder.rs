//! Test fixtures: a folder under `target/xtask-fixtures/<test-name>/`, with an optional git
//! repository.
//!
//! Fixture git calls clear their env and never read the user's global or system git config, so
//! the user's hooks and signing stay out. Every value goes through `-c` and `GIT_*` variables on
//! the one command, and commits pass `--no-verify`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::git::NULL_DEVICE;

/// The fixed author and committer.
const NAME: &str = "fixture";
const EMAIL: &str = "fixture@example.invalid";
/// The fixed author and committer date, 2026-01-01 00:00:00 UTC.
const DATE: &str = "1767225600 +0000";

/// Variables kept from the test process: the program search path and, on Windows, the
/// system folder that git needs to start.
const KEPT_VARIABLES: &[&str] = &["PATH", "SYSTEMROOT"];

/// Git by its full path, the file that the integration tests use too.
#[path = "../../tests/support/git.rs"]
mod git;

/// A git command that starts without a copy of the test process.
pub(crate) fn git_command() -> Command {
    Command::new(git::program())
}

/// Clears the env of a git command and refills only what git needs. `HOME` is `home`, and no
/// global or system config is read. Any `GIT_*` variable of the outer process, such as
/// `GIT_INDEX_FILE` from a hook or `GIT_CONFIG_COUNT`, is gone.
pub(crate) fn isolate(command: &mut Command, home: &Path) {
    command.env_clear();
    for name in KEPT_VARIABLES {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        // See `language.rs`: without it each start of Git is slow on macOS.
        .env("LANG", "C")
        .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
        .env("GIT_CONFIG_NOSYSTEM", "1");
}

/// A fixture folder for one test.
#[derive(Debug)]
pub(crate) struct Fixture {
    root: PathBuf,
}

pub(crate) type Files = Vec<(PathBuf, Vec<u8>)>;

/// The folders of the fixtures that exist now. Tests run at the same time, and two with one name
/// would write into the files of each other.
fn in_use() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    static IN_USE: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    IN_USE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Fixture {
    fn drop(&mut self) {
        in_use().remove(&self.root);
    }
}

/// The most files for which a commit is kept.
const KEPT_FILES: usize = 200;

/// A name for everything that decides what a first commit is: each file, link and mode below
/// `top`, the settings in `.git` among them, and the message. `None` for a large folder and for
/// what cannot be read.
fn state_of(top: &Path, message: &str) -> Option<String> {
    let mut all = BTreeMap::new();
    let mut folders = vec![top.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).ok()? {
            let path = entry.ok()?.path();
            let meta = path.symlink_metadata().ok()?;
            let body = if meta.is_dir() {
                folders.push(path.clone());
                Vec::new()
            } else if meta.is_symlink() {
                std::fs::read_link(&path)
                    .ok()?
                    .into_os_string()
                    .into_encoded_bytes()
            } else if meta.is_file() {
                std::fs::read(&path).ok()?
            } else {
                return None;
            };
            let name = path.strip_prefix(top).ok()?.to_owned();
            all.insert(name, (mode_of(&meta), crate::sha256::hex(&body)));
        }
        if all.len() > KEPT_FILES {
            return None;
        }
    }
    Some(crate::sha256::hex(format!("{message}\0{all:?}").as_bytes()))
}

#[cfg(unix)]
fn mode_of(meta: &std::fs::Metadata) -> u32 {
    std::os::unix::fs::MetadataExt::mode(meta)
}

#[cfg(not(unix))]
fn mode_of(meta: &std::fs::Metadata) -> u32 {
    u32::from(meta.is_dir()) + 2 * u32::from(meta.is_symlink())
}

/// Each file below `top` with its content, by its path from `top`.
pub(crate) fn files_below(top: &Path) -> Files {
    let mut files = Vec::new();
    let mut folders = vec![top.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("list a git folder") {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(top).expect("a path below").to_owned();
                files.push((name, std::fs::read(&path).expect("read a git file")));
            }
        }
    }
    files
}

impl Fixture {
    /// Creates `target/xtask-fixtures/<test_name>/`, after removing an older copy.
    pub(crate) fn new(test_name: &str) -> Self {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/xtask-fixtures");
        Self::at(folder.join(test_name))
    }

    /// As [`Fixture::new`], in the temporary folder. Cargo reads the settings files of each folder
    /// above a crate, so below the home folder a test also gets the user's own.
    pub(crate) fn outside_home(test_name: &str) -> Self {
        let checkout = crate::sha256::hex(env!("CARGO_MANIFEST_DIR").as_bytes());
        let folder = std::env::temp_dir().join(format!("harness-fixtures-{}", &checkout[..16]));
        Self::at(folder.join(test_name))
    }

    fn at(root: PathBuf) -> Self {
        let is_free = in_use().insert(root.clone());
        assert!(is_free, "two fixtures have the name {}", root.display());
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("remove the old fixture");
        }
        std::fs::create_dir_all(&root).expect("create the fixture folder");
        Self { root }
    }

    /// The fixture folder.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Writes `text` to `path` under the fixture, creating parent folders.
    pub(crate) fn write(&self, path: &str, text: &str) {
        let full = self.root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("create the parent folder");
        }
        std::fs::write(&full, text).expect("write the fixture file");
    }

    /// Each file and link outside `.git`, with its text or target. A test compares two of these
    /// to show that a refused command changed nothing.
    pub(crate) fn files(&self) -> std::collections::BTreeMap<PathBuf, String> {
        let mut out = std::collections::BTreeMap::new();
        let mut folders = vec![self.root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder)
                .expect("read the folder")
                .flatten()
            {
                let path = entry.path();
                let kind = entry.file_type().expect("read the file type");
                if kind.is_dir() && entry.file_name() != ".git" {
                    folders.push(path);
                } else if kind.is_symlink() {
                    let target = std::fs::read_link(&path).expect("read the link");
                    out.insert(path, format!("link to {}", target.display()));
                } else if kind.is_file() {
                    let bytes = std::fs::read(&path).expect("read the file");
                    out.insert(path, String::from_utf8_lossy(&bytes).into_owned());
                }
            }
        }
        out
    }

    /// Runs `git init` with `main` as the first branch and no template, so no sample hooks.
    ///
    /// Git makes the first empty repository of the process; the next ones are copies of it.
    pub(crate) fn git_init(&self) {
        static BLANK: std::sync::OnceLock<Vec<(PathBuf, Vec<u8>)>> = std::sync::OnceLock::new();
        let init = |fixture: &Self| fixture.git(&["init", "--quiet", "--template="]);
        let git_dir = self.root.join(".git");
        if git_dir.exists() {
            init(self);
            return;
        }
        let files = BLANK.get_or_init(|| {
            // `cargo nextest` runs each test in a process of its own, several at a time.
            let seed = Self::new(&format!("blank-git-dir-{}", std::process::id()));
            init(&seed);
            let files = files_below(&seed.root.join(".git"));
            std::fs::remove_dir_all(&seed.root).expect("remove the seed");
            files
        });
        for folder in ["objects/info", "objects/pack", "refs/heads", "refs/tags"] {
            std::fs::create_dir_all(git_dir.join(folder)).expect("create a git folder");
        }
        for (name, body) in files {
            std::fs::write(git_dir.join(name), body).expect("write a git file");
        }
    }

    /// Stages everything and commits it without hooks. Returns the new commit SHA.
    ///
    /// Git makes the first commit of a repository once in the process. A repository with the same
    /// files and the same message gets a copy: hundreds of tests start with one of a few.
    pub(crate) fn commit(&self, message: &str) -> String {
        static FIRST: Mutex<BTreeMap<String, Files>> = Mutex::new(BTreeMap::new());
        let git_dir = self.root.join(".git");
        let is_first = git_dir.is_dir() && !git_dir.join("index").exists();
        let key = is_first.then(|| state_of(&self.root, message)).flatten();
        let first = || FIRST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(files) = key.as_ref().and_then(|key| first().get(key).cloned()) {
            for (name, body) in files {
                let path = git_dir.join(name);
                std::fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
                std::fs::write(path, body).expect("write a git file");
            }
            return git::head(&self.root).expect("the head of the copy");
        }
        let head = self.commit_with(git_command, message);
        if let Some(key) = key {
            first().insert(key, files_below(&git_dir));
        }
        head
    }

    /// Makes the branch `name` at `HEAD` and goes there, as `git switch -c` does, without a start of
    /// Git and without a line in the log of `HEAD`.
    pub(crate) fn branch(&self, name: &str) {
        let git_dir = self.root.join(".git");
        let head = git::head(&self.root).expect("a commit at the head");
        let branch = git_dir.join("refs/heads").join(name);
        assert!(!branch.exists(), "the branch {name} exists");
        std::fs::create_dir_all(branch.parent().expect("a folder")).expect("make a folder");
        std::fs::write(branch, format!("{head}\n")).expect("write the branch");
        let link = format!("ref: refs/heads/{name}\n");
        std::fs::write(git_dir.join("HEAD"), link).expect("write the head");
    }

    /// As [`Fixture::commit`], with each git command started from `make`. A test uses it to
    /// show that env set on the command does not reach git.
    pub(crate) fn commit_with(&self, make: impl Fn() -> Command, message: &str) -> String {
        self.git_with(make(), &["add", "-A"]);
        let commit = [
            "commit",
            "--quiet",
            "--no-verify",
            "--allow-empty",
            "-m",
            message,
        ];
        self.git_with(make(), &commit);
        git::head(&self.root).unwrap_or_else(|| self.git_with(make(), &["rev-parse", "HEAD"]))
    }

    /// Runs git in the fixture with the fixed identity and no outside config. Returns stdout,
    /// trimmed.
    pub(crate) fn git(&self, args: &[&str]) -> String {
        self.git_with(git_command(), args)
    }

    /// As [`Fixture::git`], starting from `command`. Its env is cleared first.
    pub(crate) fn git_with(&self, mut command: Command, args: &[&str]) -> String {
        let ceiling = self.root.parent().unwrap_or(&self.root);
        isolate(&mut command, &self.root);
        command
            .current_dir(&self.root)
            .env("GIT_CEILING_DIRECTORIES", ceiling)
            .env("GIT_AUTHOR_NAME", NAME)
            .env("GIT_AUTHOR_EMAIL", EMAIL)
            .env("GIT_AUTHOR_DATE", DATE)
            .env("GIT_COMMITTER_NAME", NAME)
            .env("GIT_COMMITTER_EMAIL", EMAIL)
            .env("GIT_COMMITTER_DATE", DATE)
            .args(["-c", "commit.gpgsign=false"])
            .args(["-c", "maintenance.auto=false"])
            // On macOS each new ref waits for the disk.
            .args(["-c", "core.fsync=none"])
            .args(["-c", "init.defaultBranch=main"])
            .args(["-c", &format!("core.hooksPath={NULL_DEVICE}")])
            .args(args);
        let output = command.output().expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A git command whose own env plants a `pre-commit` hook through `GIT_CONFIG_COUNT`.
    fn planted(hooks: &Path) -> Command {
        let mut command = Command::new("git");
        command
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.hooksPath")
            .env("GIT_CONFIG_VALUE_0", hooks);
        command
    }

    #[cfg(unix)]
    fn plant_hook(fixture: &Fixture) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let hooks = fixture.root().join("hooks");
        let marker = fixture.root().join("hook-ran");
        std::fs::create_dir_all(&hooks).unwrap();
        let hook = hooks.join("pre-commit");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        (hooks, marker)
    }

    #[cfg(unix)]
    #[test]
    fn planted_hook_runs_without_isolation() {
        let fixture = Fixture::new("planted_hook_runs_without_isolation");
        fixture.git_init();
        let (hooks, marker) = plant_hook(&fixture);
        fixture.write("a.md", "a\n");
        fixture.git(&["add", "-A"]);
        let status = crate::scaffold::source::own_repo(&mut planted(&hooks))
            .current_dir(fixture.root())
            .env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "commit.gpgsign=false", "-c", "user.name=x"])
            .args([
                "-c",
                "user.email=x@example.invalid",
                "commit",
                "-q",
                "-m",
                "a",
            ])
            .status()
            .unwrap();
        assert!(status.success());
        assert!(
            marker.exists(),
            "the planted hook must work for the next test to mean anything"
        );
    }

    #[cfg(unix)]
    #[test]
    fn fixture_commit_ignores_planted_hook() {
        let fixture = Fixture::new("fixture_commit_ignores_planted_hook");
        fixture.git_init();
        let (hooks, marker) = plant_hook(&fixture);
        fixture.write("a.md", "a\n");
        let sha = fixture.commit_with(|| planted(&hooks), "a");
        assert!(crate::git::is_object_id(&sha), "{sha}");
        assert!(
            !marker.exists(),
            "the fixture ran a hook from the outer env"
        );
    }

    #[test]
    fn a_copy_of_a_first_commit_is_that_commit() {
        let make = |name: &str, text: &str, message: &str| {
            let fixture = Fixture::new(name);
            fixture.git_init();
            fixture.write("src/a.md", text);
            let head = fixture.commit(message);
            (fixture, head)
        };
        let (_, first) = make("first_commit_1", "a\n", "a");
        let (copy, second) = make("first_commit_2", "a\n", "a");
        assert_eq!(second, first);
        assert_eq!(copy.git(&["status", "--porcelain"]), "");
        assert_eq!(copy.git(&["log", "--format=%H %s"]), format!("{first} a"));
        copy.git(&["fsck", "--strict"]);
        copy.write("src/a.md", "b\n");
        assert_eq!(copy.git(&["diff", "--name-only"]), "src/a.md");
        assert_ne!(make("first_commit_3", "b\n", "a").1, first);
        assert_ne!(make("first_commit_4", "a\n", "b").1, first);
    }

    #[test]
    #[should_panic(expected = "two fixtures have the name")]
    fn two_fixtures_with_one_name_are_refused() {
        let _first = Fixture::new("fixture_with_one_name");
        Fixture::new("fixture_with_one_name");
    }

    #[test]
    fn a_new_branch_is_the_one_that_git_makes() {
        let fixture = Fixture::new("fixture_branch");
        fixture.git_init();
        fixture.write("a.md", "a\n");
        let head = fixture.commit("a");
        fixture.branch("feat/x");
        assert_eq!(fixture.git(&["branch", "--show-current"]), "feat/x");
        assert_eq!(
            fixture.git(&["rev-parse", "feat/x", "main"]),
            format!("{head}\n{head}")
        );
        assert_eq!(fixture.git(&["status", "--porcelain"]), "");
        fixture.write("a.md", "b\n");
        let next = fixture.commit("b");
        assert_eq!(
            fixture.git(&["rev-parse", "feat/x", "main"]),
            format!("{next}\n{head}")
        );
        fixture.git(&["fsck", "--strict"]);
    }

    #[test]
    fn git_init_copies_no_template() {
        let fixture = Fixture::new("git_init_copies_no_template");
        fixture.git_init();
        assert!(
            !fixture
                .root()
                .join(".git")
                .join("hooks")
                .join("pre-commit.sample")
                .exists()
        );
        assert!(!fixture.root().join(".git").join("description").exists());
    }

    #[test]
    fn fixture_git_sees_no_outer_variables() {
        let fixture = Fixture::new("fixture_git_sees_no_outer_variables");
        fixture.git_init();
        let mut command = Command::new("git");
        command.env("GIT_INDEX_FILE", "/nonexistent/index");
        let listed = fixture.git_with(command, &["ls-files"]);
        assert_eq!(listed, "");
    }
}
