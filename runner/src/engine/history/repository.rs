//! The `Repository` type.

use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use super::super::answer::Reason;
use super::super::facts::ObjectId;
use crate::git::partial::{has_promised_packs, offline};
use crate::git::{self, EMPTY_TREE, EMPTY_TREE_SHA256, NULL_DEVICE};
use crate::store::{Context, Kind};

/// The options of each log, so that a commit gives the same facts under any settings of the user
/// and in any worktree. A changed option changes the context of the stored rows.
const FIXED: [&str; 16] = [
    "log",
    "-z",
    "--stdin",
    "--root",
    "--no-color",
    "--no-show-signature",
    "--no-textconv",
    "--diff-algorithm=myers",
    "--encoding=UTF-8",
    "--ignore-submodules=none",
    "--indent-heuristic",
    "--submodule=short",
    "--raw",
    "-l1000",
    // An empty field, then what `Header` reads. Git ends the message with a zero byte.
    "--format=%x00%H%x00%P%x00%ct%x00%at%x00%aE%x00%B",
    "-O",
];

/// What only a setting can say, because an option would ask for a patch. Patches show one line
/// around the changed ones: with none, Git compares in another way than for `--numstat` and can
/// find other lines. An empty line there keeps its space.
const SETTINGS: [&str; 2] = ["diff.context=1", "diff.suppressBlankEmpty=false"];

/// The mailmap is the file at the root of the checkout, which everybody has, and no other. An empty
/// setting turns off the files that only this machine has.
const MAILMAP: [&str; 2] = ["mailmap.file=", "mailmap.blob="];

/// The files that make facts of what Git prints. A changed rule must not meet the answers of the
/// old one in the store, and nobody has to remember that.
const RULES: [&str; 4] = [
    include_str!("title.rs"),
    include_str!("commit_reader.rs"),
    include_str!("line_reader.rs"),
    include_str!("log_reader.rs"),
];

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
    /// The text of the mailmap, which decides who wrote a commit.
    mailmap: Vec<u8>,
}

impl Repository {
    /// Asks Git about the checkout at `root`, whose head is `head`.
    pub(super) fn open(root: &Path, head: &ObjectId) -> Result<Self, Reason> {
        let (_, common) = git::folders(root).ok_or(Reason::Unreadable)?;
        let version = answer(start(offline(root).arg("version"))?)?;
        let is_long = head.as_bytes().len() == 32;
        let empty_tree = if is_long {
            EMPTY_TREE_SHA256
        } else {
            EMPTY_TREE
        };
        let attributes = knows_attributes(&version).then_some(empty_tree);
        // Git reads this file whatever the options say.
        let has_own = has_content(&common.join("info/attributes"))?;
        Ok(Self {
            root: root.to_owned(),
            cuts: cuts(&common)?,
            mailmap: mailmap(root)?,
            is_partial: has_promised_packs(&common).map_err(unreadable)?,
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
        parts.push(&self.mailmap);
        parts.extend(self.attributes.map(str::as_bytes));
        parts.extend(
            SETTINGS
                .iter()
                .chain(&MAILMAP)
                .chain(&RULES)
                .map(|part| part.as_bytes()),
        );
        parts.extend(FIXED.iter().chain(options).map(|option| option.as_bytes()));
        Some(Context::new(kind, &parts))
    }

    /// The command that prints commits. It reads their names from its input.
    pub(super) fn log(&self, options: &[&str]) -> Command {
        let mut command = offline(&self.root);
        if let Some(tree) = self.attributes {
            command.arg(format!("--attr-source={tree}"));
        }
        command.args(["-c", &format!("core.attributesFile={NULL_DEVICE}")]);
        // Above this size a file has no lines. The user can set another one.
        command.args(["-c", "core.bigFileThreshold=512m"]);
        command.args(
            SETTINGS
                .iter()
                .chain(&MAILMAP)
                .flat_map(|setting| ["-c", setting]),
        );
        command.args(FIXED).arg(NULL_DEVICE).args(options);
        command
    }

    /// At most `most` commits from `head` on, newest first, each with the time of its committer.
    pub(super) fn list(&self, head: &ObjectId, most: usize) -> Result<Vec<Dated>, Reason> {
        let mut command = offline(&self.root);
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

/// The first lines of commits.
impl Repository {
    /// Those of at most `most` commits from `head` on that are no merges, newest first.
    pub(super) fn headers(&self, head: &ObjectId, most: usize) -> Result<Vec<String>, Reason> {
        let mut command = offline(&self.root);
        command.args([
            "log",
            "-z",
            "--no-merges",
            "--no-color",
            "--no-show-signature",
        ]);
        command.args([
            "--encoding=UTF-8",
            "--format=%B",
            &format!("--max-count={most}"),
        ]);
        let text = answer(start(command.arg(head.to_string()).arg("--"))?)?;
        let all = text.split(|&byte| byte == 0).map(<[u8]>::trim_ascii_start);
        let all = all.filter(|message| !message.is_empty());
        let first = |message: &[u8]| {
            let line = message.split(|&byte| byte == b'\n').next();
            String::from_utf8_lossy(line.unwrap_or_default()).into_owned()
        };
        Ok(all.map(first).collect())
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

fn start(command: &mut Command) -> Result<Child, Reason> {
    crate::launch::spawn(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )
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

/// The text of `.mailmap`. Git follows no link there.
fn mailmap(root: &Path) -> Result<Vec<u8>, Reason> {
    let path = root.join(".mailmap");
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => read_or_empty(&path),
        Err(error) if !is_absent(&error) => Err(Reason::Unreadable),
        _ => Ok(Vec::new()),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that reads what the log prints decides what is stored.
    #[test]
    fn each_file_with_rules_is_part_of_the_context() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/engine/history");
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            let is_reader = name.ends_with("_reader.rs") || name == "title.rs";
            if is_reader {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(RULES.contains(&&*text), "{name}");
            }
        }
    }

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
