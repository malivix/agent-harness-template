//! The `Repository` type.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use super::super::answer::Reason;
use super::super::facts::ObjectId;
use crate::git::{EMPTY_TREE, EMPTY_TREE_SHA256};
use crate::store::{Context, Kind};

#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";
#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";

/// Variables that name another repository or another form of the output.
const REMOVED: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_ATTR_SOURCE",
    "GIT_SHALLOW_FILE",
    "GIT_GRAFT_FILE",
    "GIT_DIFF_OPTS",
    "GIT_EXTERNAL_DIFF",
];

/// The options of each log, so that a commit gives the same facts under any settings of the user
/// and in any worktree. A changed option changes the context of the stored rows.
const FIXED: [&str; 20] = [
    "log",
    "-z",
    "--stdin",
    "--root",
    "--no-diff-merges",
    "--no-color",
    "--no-ext-diff",
    "--no-relative",
    "--no-show-signature",
    "--no-textconv",
    "--diff-algorithm=myers",
    "--encoding=UTF-8",
    "--ignore-submodules=none",
    "--indent-heuristic",
    "--inter-hunk-context=0",
    "--submodule=short",
    "--raw",
    "-l1000",
    // An empty field, then what `Header` reads. Git ends the message with a zero byte.
    "--format=%x00%H%x00%P%x00%ct%x00%at%x00%ae%x00%B",
    "-O",
];

/// Patches show one line around the changed ones. With none, Git compares in another way than for
/// `--numstat` and can find other lines.
const CONTEXT: &str = "diff.context=1";

/// The repository of a checkout: what it holds and how its log is asked.
#[derive(Debug)]
pub(super) struct Repository {
    root: PathBuf,
    /// The Git folder that all worktrees share.
    common: PathBuf,
    /// The answer of `git version`.
    version: Vec<u8>,
    /// The commits at the cut of a shallow clone. Each shows its whole tree as added.
    cuts: BTreeSet<ObjectId>,
    /// The clone fetches old files only when somebody reads them.
    is_partial: bool,
    /// The empty tree, as the source of attributes, when Git knows that option.
    attributes: Option<&'static str>,
    /// Nothing outside of a commit changes its facts.
    is_stable: bool,
}

impl Repository {
    /// Asks Git about the checkout at `root`, whose head is `head`.
    pub(super) fn open(root: &Path, head: &ObjectId) -> Result<Self, Reason> {
        // Side by side, because each start of Git takes some milliseconds.
        let mut ask_version = git(root);
        let version = start(ask_version.arg("version"));
        let mut ask_folder = git(root);
        ask_folder.args(["rev-parse", "--path-format=absolute", "--git-common-dir"]);
        let folder = start(&mut ask_folder);
        let version = answer(version?)?;
        let folder = answer(folder?)?;
        let folder = folder.strip_suffix(b"\n").unwrap_or(&folder);
        let common = path_of(folder);
        let is_long = head.as_bytes().len() == 32;
        let empty_tree = if is_long {
            EMPTY_TREE_SHA256
        } else {
            EMPTY_TREE
        };
        let attributes = knows_attributes(&version).then_some(empty_tree);
        // Git reads both files whatever the options say.
        let has_own = has_content(&common.join("info/attributes"))?
            || has_content(&common.join("info/grafts"))?;
        Ok(Self {
            root: root.to_owned(),
            cuts: cuts(&common)?,
            is_partial: has_promised_packs(&common)?,
            is_stable: attributes.is_some() && !has_own,
            common,
            version,
            attributes,
        })
    }

    pub(super) fn is_partial(&self) -> bool {
        self.is_partial
    }

    /// Whether the clone is cut at `commit`, so its files are not those that it changed.
    pub(super) fn is_cut(&self, commit: &ObjectId) -> bool {
        self.cuts.contains(commit)
    }

    /// Checks after a log that the clone is still cut at the same commits.
    ///
    /// # Errors
    ///
    /// [`Reason::ChangedMeanwhile`]: a commit may have shown its whole tree.
    pub(super) fn check_cuts(&self) -> Result<(), Reason> {
        if cuts(&self.common)? == self.cuts {
            Ok(())
        } else {
            Err(Reason::ChangedMeanwhile)
        }
    }

    /// The context of stored rows that are read with `options`. `None` when something besides the
    /// commit changes its facts; then nothing is stored.
    pub(super) fn context(&self, kind: Kind, options: &[&str]) -> Option<Context> {
        if self.is_partial || !self.is_stable {
            return None;
        }
        let mut parts = vec![&*self.version];
        parts.extend(self.attributes.map(str::as_bytes));
        parts.push(CONTEXT.as_bytes());
        parts.extend(FIXED.iter().chain(options).map(|option| option.as_bytes()));
        Some(Context::new(kind, &parts))
    }

    /// The command that prints commits. It reads their names from its input.
    pub(super) fn log(&self, options: &[&str]) -> Command {
        let mut command = git(&self.root);
        if let Some(tree) = self.attributes {
            command.arg(format!("--attr-source={tree}"));
        }
        command.args(["-c", &format!("core.attributesFile={NULL_DEVICE}")]);
        // Above this size a file has no lines. The user can set another one.
        command.args(["-c", "core.bigFileThreshold=512m"]);
        // As a setting, because the option would ask for a patch.
        command.args(["-c", CONTEXT]);
        command.args(FIXED).arg(NULL_DEVICE).args(options);
        command
    }

    /// At most `most` commits from `head` on, newest first, each with the time of its committer.
    pub(super) fn list(&self, head: &ObjectId, most: usize) -> Result<Vec<Dated>, Reason> {
        let mut command = git(&self.root);
        command.args(["rev-list", "--timestamp", &format!("--max-count={most}")]);
        let text = answer(start(command.arg(head.to_string()))?)?;
        let text = std::str::from_utf8(&text).map_err(unreadable)?;
        text.lines()
            .map(|line| {
                let (time, id) = line.split_once(' ').ok_or(Reason::Unreadable)?;
                Ok(Dated {
                    id: ObjectId::parse(id).ok_or(Reason::Unreadable)?,
                    time: time.parse().map_err(unreadable)?,
                })
            })
            .collect()
    }
}

/// A commit and the time at which it was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dated {
    pub(super) id: ObjectId,
    pub(super) time: i64,
}

/// An error of the system or of a parser, as the reason that a row shows.
pub(super) fn unreadable<E>(_error: E) -> Reason {
    Reason::Unreadable
}

/// The path that Git prints as `bytes`. On Unix a name can be any bytes.
#[cfg(unix)]
pub(super) fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt as _;
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

#[cfg(not(unix))]
pub(super) fn path_of(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from(String::from_utf8_lossy(bytes).into_owned()))
}

/// Git in `root`. It runs no program of the repository, takes a commit by its own content and
/// fetches nothing.
fn git(root: &Path) -> Command {
    #[cfg(not(test))]
    let mut command = Command::new("git");
    #[cfg(test)]
    let mut command = crate::fixture::git_command();
    #[cfg(test)]
    crate::fixture::isolate(&mut command, root);
    command.current_dir(root);
    for name in REMOVED {
        command.env_remove(name);
    }
    command.env("GIT_NO_REPLACE_OBJECTS", "1");
    command.env("GIT_NO_LAZY_FETCH", "1");
    command.args(["--no-pager", "-c", "core.fsmonitor=false"]);
    command.args(["-c", &format!("core.hooksPath={NULL_DEVICE}")]);
    command
}

fn start(command: &mut Command) -> Result<Child, Reason> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unreadable)
}

fn answer(child: Child) -> Result<Vec<u8>, Reason> {
    let output = child.wait_with_output().map_err(unreadable)?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(Reason::Unreadable)
    }
}

/// `--attr-source` came with Git 2.41.
fn knows_attributes(version: &[u8]) -> bool {
    let text = String::from_utf8_lossy(version);
    let numbers = text.trim().strip_prefix("git version ").unwrap_or_default();
    let mut numbers = numbers
        .split('.')
        .map_while(|part| part.parse::<u32>().ok());
    let mut next = || numbers.next().unwrap_or(0);
    (next(), next()) >= (2, 41)
}

/// The bytes of a file, or none when it is not there.
fn read_or_empty(path: &Path) -> Result<Vec<u8>, Reason> {
    match std::fs::read(path) {
        Err(error) if is_absent(&error) => Ok(Vec::new()),
        bytes => bytes.map_err(unreadable),
    }
}

fn is_absent(error: &io::Error) -> bool {
    error.kind() == ErrorKind::NotFound
}

fn has_content(path: &Path) -> Result<bool, Reason> {
    Ok(!read_or_empty(path)?.trim_ascii().is_empty())
}

fn cuts(common: &Path) -> Result<BTreeSet<ObjectId>, Reason> {
    let bytes = read_or_empty(&common.join("shallow"))?;
    let text = std::str::from_utf8(&bytes).map_err(unreadable)?;
    let ids = text.lines().map(ObjectId::parse);
    ids.map(|id| id.ok_or(Reason::Unreadable)).collect()
}

/// Git marks each pack from a server that can send the missing objects later.
fn has_promised_packs(common: &Path) -> Result<bool, Reason> {
    let packs = match std::fs::read_dir(common.join("objects/pack")) {
        Err(error) if is_absent(&error) => return Ok(false),
        packs => packs.map_err(unreadable)?,
    };
    for pack in packs {
        let path = pack.map_err(unreadable)?.path();
        if path.extension().is_some_and(|ending| ending == "promisor") {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_versions_do_not_know_the_source_of_attributes() {
        for (version, expected) in [
            ("git version 2.98.0\n", true),
            ("git version 2.41.0.windows.1\n", true),
            ("git version 2.50.1 (Apple Git-155)\n", true),
            ("git version 3.0.0\n", true),
            ("git version 2.40.9\n", false),
            ("git version 1.99.0\n", false),
            ("something else", false),
        ] {
            assert_eq!(knows_attributes(version.as_bytes()), expected, "{version}");
        }
    }
}
