//! Git helpers for checks.
//!
//! Every function runs git as a program with an argument list, never through a shell, from the
//! given root. A revision that starts with `-` is refused, so git never reads it as an option.
//! Paths come back relative to the root, sorted and without repeats.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::exit::HarnessError;
use crate::launch;

pub(crate) mod blobs;
pub(crate) use blobs::ObjectId;
mod commit;
pub use commit::Commit;

mod files_tree;
mod ignore_rule;

pub mod partial;
pub(crate) mod reader;
pub(crate) mod staged;
pub mod worktree;
pub(crate) use files_tree::FilesTree;
pub use ignore_rule::IgnoreRule;

/// The null device. A hooks path there holds no hook.
pub(crate) const NULL_DEVICE: &str = "/dev/null";

/// Variables that would point git at another repository than the one at the root, at attributes
/// from another tree than the checkout's own, or at another form of a diff.
const REPO_VARIABLES: &[&str] = &[
    "GIT_DIR",
    "GIT_COMMON_DIR",
    "GIT_WORK_TREE",
    "GIT_ATTR_SOURCE",
    "GIT_SHALLOW_FILE",
    "GIT_DIFF_OPTS",
    "GIT_EXTERNAL_DIFF",
];

/// Whether a git call keeps the caller's `GIT_INDEX_FILE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Index {
    /// Keep it. Read the index a pre-commit hook names.
    Keep,
    /// Remove it, so git reads the index of the checkout at the root.
    Drop,
}

/// Which changes [`changed_files`] lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changes {
    /// The staged paths only, index against `HEAD`, as `verify --staged` reads them.
    Staged,
    /// The working tree against a base, plus untracked files that are not ignored.
    WorkingTree,
}

fn environment(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "install git and run harness inside a git checkout".to_owned(),
    }
}

/// A git command in `root` that reads the repository at `root` only.
fn plain_command(root: &Path, index: Index) -> Command {
    #[cfg(not(test))]
    let mut command = Command::new("git");
    #[cfg(test)]
    let mut command = crate::fixture::git_command();
    command.current_dir(root);
    for name in REPO_VARIABLES {
        command.env_remove(name);
    }
    if index == Index::Drop {
        command.env_remove("GIT_INDEX_FILE");
    }
    command
}

/// The git command every helper runs. In tests its env is the scoped fixture env instead, so
/// no outer `GIT_*` variable reaches a fixture repository.
///
/// The files are those at `root`. `core.worktree` in the repository's config can name another
/// folder, and git would then compare the files there.
///
/// Replace objects are off for every call. A `git replace` keeps the SHA of a commit and
/// shows another tree, so with them on a SHA no longer names its content.
///
/// Hooks and `core.fsmonitor` are off too. The repository's config can name a tracked file for
/// them, so git would run a program of the branch it reads or checks out.
fn command(root: &Path, index: Index) -> Command {
    #[cfg(test)]
    let mut command = {
        tests::CALLS.set(tests::CALLS.get() + 1);
        let mut command = plain_command(root, index);
        crate::fixture::isolate(&mut command, root);
        command
    };
    #[cfg(not(test))]
    let mut command = plain_command(root, index);
    // Below the top of a checkout, and beside an empty `.git`, git takes a repository further up.
    let own = root.join(".git");
    if own.is_file() || own.join("HEAD").is_file() {
        command.env("GIT_WORK_TREE", ".");
    }
    command.env("GIT_NO_REPLACE_OBJECTS", "1");
    // Grafts change the parents of a commit in the same way. No file can stand below a device.
    command.env("GIT_GRAFT_FILE", format!("{NULL_DEVICE}/none"));
    command.args(["-c", "core.fsmonitor=false"]);
    command.args(["-c", &format!("core.hooksPath={NULL_DEVICE}")]);
    for event in [
        "post-checkout",
        "post-index-change",
        "reference-transaction",
    ] {
        command.args(["-c", &format!("hook.{event}.enabled=false")]);
    }
    command
}

/// Whether git tracks anything in `.jj`, in any spelling. jj itself never lets git do that.
pub(crate) fn tracks_jj(root: &Path) -> bool {
    run(root, &["ls-files", "-z", "--", ":(icase).jj"])
        .map_or(true, |output| !output.stdout.is_empty())
}

/// The `-c` flags that, with those of [`command`], turn off each config setting that can change
/// file content during a checkout or an add: the attributes file, line end conversion, the
/// untracked cache, sparse checkout and submodule recursion.
fn neutral_flags() -> Vec<String> {
    [
        format!("core.attributesFile={NULL_DEVICE}"),
        "core.autocrlf=false".to_owned(),
        "core.safecrlf=false".to_owned(),
        "core.untrackedCache=false".to_owned(),
        "core.sparseCheckout=false".to_owned(),
        "submodule.recurse=false".to_owned(),
    ]
    .into_iter()
    .flat_map(|pair| ["-c".to_owned(), pair])
    .collect()
}

/// Runs git with `args` in `root`. Only a git that cannot start is an error here.
fn run(root: &Path, args: &[&str]) -> Result<Output, HarnessError> {
    run_with(root, args, Index::Drop)
}

fn run_with(root: &Path, args: &[&str], index: Index) -> Result<Output, HarnessError> {
    git_output(command(root, index).args(args))
}

/// [`run`] with each hook of the git config off by its name too. Git 2.54 runs such hooks and
/// does not know the switch per event that [`command`] sets.
fn run_hookless(root: &Path, args: &[&str]) -> Result<Output, HarnessError> {
    let named = r"^hook\..*\.command$";
    let found = run(
        root,
        &["config", "-z", "--name-only", "--get-regexp", named],
    )?;
    let mut git = command(root, Index::Drop);
    for key in String::from_utf8_lossy(&found.stdout).split_terminator('\0') {
        if let Some(hook) = key.strip_suffix(".command") {
            git.args(["-c", &format!("{hook}.enabled=false")]);
        }
    }
    git_output(git.args(args))
}

/// [`run_hookless`], with a non-zero exit as an error.
fn run_hookless_ok(root: &Path, args: &[&str]) -> Result<String, HarnessError> {
    output_text(root, args, &run_hookless(root, args)?)
}

fn git_output(command: &mut Command) -> Result<Output, HarnessError> {
    launch::output(command).map_err(|error| start_error(&error))
}

/// Describe a Git process that could not start.
pub(crate) fn start_error(error: &std::io::Error) -> HarnessError {
    environment(format!("git did not run: {error}"))
}

/// A Git that runs beside the caller, which asks for the answer later.
#[derive(Debug)]
pub(crate) struct Started {
    root: PathBuf,
    args: Vec<String>,
    answer: std::thread::JoinHandle<std::io::Result<Output>>,
}

impl Started {
    fn new(root: &Path, args: &[&str]) -> Result<Self, HarnessError> {
        let mut git = command(root, Index::Drop);
        git.args(args);
        // The thread empties the pipe, so that Git ends also when nobody asks.
        let answer = std::thread::Builder::new().spawn(move || launch::output(&mut git));
        Ok(Self {
            root: root.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            answer: answer.map_err(|error| start_error(&error))?,
        })
    }

    /// The answer as [`run_ok`] gives it.
    fn text(self) -> Result<String, HarnessError> {
        let output = match self.answer.join() {
            Ok(output) => output.map_err(|error| start_error(&error))?,
            Err(panic) => std::panic::resume_unwind(panic),
        };
        let args: Vec<&str> = self.args.iter().map(String::as_str).collect();
        output_text(&self.root, &args, &output)
    }
}

/// Runs git and returns stdout. A non-zero exit is an error.
fn run_ok(root: &Path, args: &[&str]) -> Result<String, HarnessError> {
    output_text(root, args, &run(root, args)?)
}

fn output_text(root: &Path, args: &[&str], output: &Output) -> Result<String, HarnessError> {
    if !output.status.success() {
        return Err(environment(format!(
            "git {} failed in {}: {}",
            args.join(" "),
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Refuses a revision that git would read as an option.
fn reject_option(rev: &str) -> Result<(), HarnessError> {
    if rev.is_empty() || rev.starts_with('-') || rev.contains('\n') {
        return Err(HarnessError::Usage(format!(
            "`{rev}` is not a revision; give a branch name or a commit SHA"
        )));
    }
    Ok(())
}

/// The commit SHA that `rev` names, or `None` when it names no commit.
fn resolve(root: &Path, rev: &str) -> Result<Option<String>, HarnessError> {
    let spec = format!("{rev}^{{commit}}");
    if let Some([answer]) = reader::ids(root, std::slice::from_ref(&spec)).as_deref() {
        return Ok(answer.id().map(str::to_owned));
    }
    let output = run(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((output.status.success() && !sha.is_empty()).then_some(sha))
}

/// The commit SHA that each of `revs` names, as [`resolve`] gives it, from one git call.
pub(crate) fn resolve_all<const N: usize>(
    root: &Path,
    revs: [&str; N],
) -> Result<[Option<String>; N], HarnessError> {
    use std::io::Write as _;
    for rev in revs {
        reject_option(rev)?;
    }
    let specs = revs.map(|rev| format!("{rev}^{{commit}}"));
    if let Some(answers) = reader::ids(root, &specs) {
        let mut ids = answers.iter().map(|answer| answer.id().map(str::to_owned));
        return Ok(revs.map(|_| ids.next().flatten()));
    }
    let specs = specs.map(|spec| spec + "\n");
    let mut child =
        launch::batch(command(root, Index::Drop).args(["cat-file", "--batch-check=%(objectname)"]))
            .map_err(|error| start_error(&error))?;
    if let Some(mut input) = child.stdin.take() {
        // Git reads nothing outside a repository. Its empty answer then tells.
        let _closed = input.write_all(specs.concat().as_bytes()).is_err();
    }
    let output = child
        .wait_with_output()
        .map_err(|error| start_error(&error))?;
    let text = String::from_utf8_lossy(&output.stdout);
    // A name of no commit gives a line that is no ID.
    let mut lines = text.lines();
    Ok(revs.map(|_| {
        let line = lines.next().filter(|line| is_object_id(line));
        line.map(str::to_owned)
    }))
}

/// How many parents `sha` has.
fn parent_count(root: &Path, sha: &str) -> Result<usize, HarnessError> {
    let text = run_ok(root, &["rev-list", "--parents", "-n", "1", sha])?;
    Ok(text.split_whitespace().count().saturating_sub(1))
}

/// The commits of a pull request preview: what it is compared with, and where its target is now.
pub(crate) struct PreviewTarget {
    /// The first parent of the preview.
    pub(crate) base: ObjectId,
    /// The tip of the target branch.
    pub(crate) tip: ObjectId,
}

/// The target of the preview that is checked out, or `None` when it is not the preview of `head`
/// onto `branch`: `HEAD` is `preview`, its second and last parent is `head`, and its first parent
/// is on the target branch. The event can name an older commit of that branch, because the forge
/// builds the preview later than it notes the base. So Git says what the first parent is.
pub(crate) fn preview_target(
    root: &Path,
    branch: &str,
    preview: &str,
    head: &str,
) -> Result<Option<PreviewTarget>, HarnessError> {
    let line = run_ok(root, &["rev-list", "--parents", "-n", "1", "HEAD"])?;
    let mut names = line.split_whitespace();
    let (Some(checkout), Some(first), Some(second), None) =
        (names.next(), names.next(), names.next(), names.next())
    else {
        return Ok(None);
    };
    if checkout != preview || second != head {
        return Ok(None);
    }
    let (Some(base), Some(tip)) = (ObjectId::parse(first), branch_tip(root, branch)?) else {
        return Ok(None);
    };
    let is_on_target = base == tip || is_ancestor(root, base.as_str(), tip.as_str())?;
    Ok(is_on_target.then_some(PreviewTarget { base, tip }))
}

/// True when `tip` holds the commit `sha`, or is that commit.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or does not know one of the two,
/// and [`HarnessError::Usage`] for a name that starts with `-`.
pub(crate) fn is_ancestor(root: &Path, sha: &str, tip: &str) -> Result<bool, HarnessError> {
    reject_option(sha)?;
    reject_option(tip)?;
    let output = run(root, &["merge-base", "--is-ancestor", sha, tip])?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(environment(format!(
            "git could not check the history of {tip}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
    }
}

/// The paths that the merge commit `sha` changed by hand: those where it differs from the merge
/// that git makes of its parents by itself, such as a resolved conflict.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `sha` that starts with `-`.
pub(crate) fn merge_edits(root: &Path, sha: &str) -> Result<Vec<PathBuf>, HarnessError> {
    reject_option(sha)?;
    let text = run_ok(
        root,
        &[
            "show",
            "--remerge-diff",
            "--no-show-signature",
            "--no-notes",
            "--no-renames",
            "--format=",
            "--name-only",
            "-z",
            sha,
            "--",
        ],
    )?;
    Ok(paths(&text).collect())
}

/// Fills [`Commit::updated`] of each commit that merges only what `base` holds.
///
/// # Errors
///
/// Returns the error of git.
pub(crate) fn find_updates(
    root: &Path,
    base: &str,
    commits: &mut [Commit],
) -> Result<(), HarnessError> {
    for commit in commits {
        if let [_, merged] = commit.parents.as_slice()
            && is_ancestor(root, merged, base)?
        {
            commit.updated = Some(merge_edits(root, &commit.sha)?);
        }
    }
    Ok(())
}

/// Splits NUL-separated git output into paths.
pub(crate) fn paths(text: &str) -> impl Iterator<Item = PathBuf> + '_ {
    text.split('\0')
        .filter(|name| !name.is_empty())
        .map(PathBuf::from)
}

/// The merge base of `HEAD` and the default branch.
///
/// The branch is `origin/<default_branch>` when that exists, else the local branch. The answer
/// is `None` when there is no commit yet, when `HEAD` is a first commit with no parent, when
/// neither branch exists, or when the two share no commit.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a branch name that starts with `-`.
pub fn merge_base(root: &Path, default_branch: &str) -> Result<Option<String>, HarnessError> {
    let base = Tips::read(root, default_branch)?.merge_base(root)?;
    Ok(base.map(|base| base.as_str().to_owned()))
}

/// `HEAD` and the tip of a branch at one moment, from one git call.
#[derive(Debug)]
pub(crate) struct Tips {
    pub(crate) head: Option<ObjectId>,
    /// As [`branch_commit`] finds it.
    pub(crate) branch: Option<ObjectId>,
    parent: Option<String>,
}

impl Tips {
    pub(crate) fn read(root: &Path, branch: &str) -> Result<Self, HarnessError> {
        reject_option(branch)?;
        let [origin, local] = branch_refs(branch);
        let [head, parent, origin, local] = resolve_all(root, ["HEAD", "HEAD^1", &origin, &local])?;
        Ok(Self {
            head: head.as_deref().and_then(ObjectId::parse),
            branch: origin.or(local).as_deref().and_then(ObjectId::parse),
            parent,
        })
    }

    /// `None` when `HEAD` is a first commit, or one of the two is missing.
    pub(crate) fn merge_base(&self, root: &Path) -> Result<Option<ObjectId>, HarnessError> {
        let (Some(head), Some(target)) = (&self.head, &self.branch) else {
            return Ok(None);
        };
        // A parent that is named but not here is still a parent.
        if self.parent.is_none() && parent_count(root, head.as_str())? == 0 {
            return Ok(None);
        }
        if head == target {
            return Ok(Some(head.clone()));
        }
        fork_point(root, head, target)
    }
}

/// The names of a default branch in the order that counts.
fn branch_refs(name: &str) -> [String; 2] {
    [
        format!("refs/remotes/origin/{name}"),
        format!("refs/heads/{name}"),
    ]
}

/// Resolve a branch once. Only a full object ID can enter a policy comparison.
pub(crate) fn branch_tip(root: &Path, name: &str) -> Result<Option<ObjectId>, HarnessError> {
    branch_commit(root, name)?
        .map(|sha| {
            ObjectId::parse(&sha)
                .ok_or_else(|| environment(format!("invalid commit ID for {name}")))
        })
        .transpose()
}

/// Compare HEAD with the commit that supplied this pass's default policy.
pub(crate) fn merge_base_at(
    root: &Path,
    target: Option<&ObjectId>,
) -> Result<Option<String>, HarnessError> {
    if target.is_none() {
        return Ok(None);
    }
    let [head, parent] = resolve_all(root, ["HEAD", "HEAD^1"])?;
    let tips = Tips {
        head: head.as_deref().and_then(ObjectId::parse),
        branch: target.cloned(),
        parent,
    };
    let base = tips.merge_base(root)?;
    Ok(base.map(|base| base.as_str().to_owned()))
}

/// Compare two resolved commits even if a ref changes during the query.
fn fork_point(
    root: &Path,
    head: &ObjectId,
    target: &ObjectId,
) -> Result<Option<ObjectId>, HarnessError> {
    let output = run(root, &["merge-base", head.as_str(), target.as_str()])?;
    match output.status.code() {
        Some(0) => ObjectId::parse(String::from_utf8_lossy(&output.stdout).trim())
            .map(Some)
            .ok_or_else(|| environment("invalid merge base commit ID".to_owned())),
        Some(1) => Ok(None),
        _ => Err(environment(format!(
            "git merge-base failed in {}: {}",
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))),
    }
}

/// The commit of the default branch: `origin/<default_branch>` when that exists, else the
/// local branch, else `None`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Usage`] for a
/// branch name that starts with `-`.
pub fn branch_commit(root: &Path, default_branch: &str) -> Result<Option<String>, HarnessError> {
    reject_option(default_branch)?;
    let [origin, local] = branch_refs(default_branch);
    let [origin, local] = resolve_all(root, [&origin, &local])?;
    Ok(origin.or(local))
}

/// Each link and submodule that git tracks in the folder `root`, by its path from there. Empty
/// when `root` is in no checkout, also on a machine without git. With jj, the index can show a
/// link as a plain file (after `jj edit`), so there each tracked path that is a link on disk counts.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn tracked_specials(root: &Path) -> Result<Vec<PathBuf>, HarnessError> {
    let mut list = command(root, Index::Drop);
    let output = match launch::output(list.args(["ls-files", "--stage", "-z"])) {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(start_error(&error)),
    };
    if !output.status.success() {
        return Ok(Vec::new());
    }
    let with_jj = root.ancestors().any(|at| at.join(".jj").is_dir());
    let special = |line: &[u8]| {
        let is_special = line.starts_with(b"120000 ") || line.starts_with(b"160000 ");
        if !is_special && !with_jj {
            return None;
        }
        let tab = line.iter().position(|byte| *byte == b'\t')?;
        let path = path_of(line.get(tab + 1..)?);
        (is_special || root.join(&path).is_symlink()).then_some(path)
    };
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(special)
        .collect())
}

/// The path that git prints as `bytes`. A name can be any bytes.
pub(crate) fn path_of(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

/// The branch that `refs/remotes/origin/HEAD` points at, such as `main`, or `None` when the
/// clone has no such ref.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn origin_head(root: &Path) -> Result<Option<String>, HarnessError> {
    let output = run(
        root,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    )?;
    let text = String::from_utf8_lossy(&output.stdout);
    let name = text.trim().strip_prefix("refs/remotes/origin/");
    Ok(name
        .filter(|name| output.status.success() && !name.is_empty())
        .map(str::to_owned))
}

/// True when the full ref `name` exists in the repository at `root`.
fn ref_exists(root: &Path, name: &str) -> bool {
    !name.contains("/-")
        && run(root, &["show-ref", "--verify", "--quiet", name])
            .is_ok_and(|output| output.status.success())
}

/// True when the branch `name` exists at `root`, locally or as `origin/<name>`.
#[must_use]
pub fn branch_exists(root: &Path, name: &str) -> bool {
    !name.starts_with('-')
        && (ref_exists(root, &format!("refs/heads/{name}"))
            || ref_exists(root, &format!("refs/remotes/origin/{name}")))
}

/// The object ID of the empty tree in the repository at `root`, by its object format: SHA-1
/// gives [`EMPTY_TREE`], SHA-256 gives [`EMPTY_TREE_SHA256`].
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn empty_tree(root: &Path) -> Result<&'static str, HarnessError> {
    let format = run_ok(root, &["rev-parse", "--show-object-format"])?;
    Ok(if format.trim() == "sha256" {
        EMPTY_TREE_SHA256
    } else {
        EMPTY_TREE
    })
}

/// True when `text` is a full object ID: 40 hex digits (SHA-1) or 64 (SHA-256).
#[must_use]
pub fn is_object_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// True when the repository holds the object `id`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Usage`] for an
/// `id` that starts with `-`.
pub fn has_object(root: &Path, id: &str) -> Result<bool, HarnessError> {
    reject_option(id)?;
    Ok(run(root, &["cat-file", "-e", id])?.status.success())
}

/// The branch `HEAD` is on, or `None` for a detached `HEAD`. jj always detaches it, so in a jj
/// repository the bookmark of the task answers.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn current_branch(root: &Path) -> Result<Option<String>, HarnessError> {
    let output = run(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() && !name.is_empty() {
        return Ok(Some(name));
    }
    let in_jj = crate::jj::is_workspace(root);
    Ok(in_jj.then(|| crate::jj::bookmark(root)).flatten())
}

/// The commit SHA that `rev` names, or `None` when it names no commit.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Usage`] for a
/// `rev` that starts with `-`.
pub fn commit_of(root: &Path, rev: &str) -> Result<Option<String>, HarnessError> {
    reject_option(rev)?;
    resolve(root, rev)
}

/// The text of `git diff <base>`: the working tree against `base`. The flags fix the `a/` and
/// `b/` prefixes and turn off external diff programs and colour, so the user's git config
/// cannot change the text a reader parses.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `base` that starts with `-`.
pub fn diff(root: &Path, base: &str) -> Result<String, HarnessError> {
    reject_option(base)?;
    run_ok(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            "--",
        ],
    )
}

/// [`diff`] of the tracked files that match `patterns`, with every line of each file, so a
/// reader gets both versions of all changed files from one call. A rename shows as a deleted
/// and a new file.
///
/// # Errors
///
/// As [`diff`].
pub(crate) fn whole_file_diff(
    root: &Path,
    base: &str,
    patterns: &[&str],
) -> Result<String, HarnessError> {
    reject_option(base)?;
    let args = [
        "-c",
        "core.quotePath=false",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "--text",
        "--unified=2000000",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        base,
        "--",
    ];
    let mut diff = command(root, Index::Drop);
    allow_patterns(&mut diff).args(args).args(patterns);
    output_text(root, &args, &git_output(&mut diff)?)
}

/// Removes the variables that change how Git reads a pattern. Inherited literal mode would turn
/// the patterns into ordinary filenames.
fn allow_patterns(command: &mut Command) -> &mut Command {
    for name in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        command.env_remove(name);
    }
    command
}

/// The ID of the tree of `rev`, a commit or a tree. `None` when there is none.
pub(crate) fn tree_id(root: &Path, rev: &str) -> Option<String> {
    reject_option(rev).ok()?;
    let spec = format!("{rev}^{{tree}}");
    let text = run_ok(root, &["rev-parse", "--verify", "--quiet", &spec]).ok()?;
    Some(text.trim_end().to_owned())
}

/// The `HEAD` commit, and whether the checkout at `root` has no staged, unstaged or untracked
/// change, from one `git status --porcelain`. An ignored file is not a change. So a file hidden by
/// `.git/info/exclude` or a global excludes file passes, even when the head commit needs it.
/// CI checks a clean clone, where no such file exists, so its `required` job is the backstop.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn head_and_clean(root: &Path) -> Result<(Option<String>, bool), HarnessError> {
    head_and_clean_of(start_status(root)?)
}

/// Asks what [`head_and_clean_of`] answers.
pub(crate) fn start_status(root: &Path) -> Result<Started, HarnessError> {
    let args = [
        "status",
        "--porcelain=v2",
        "--branch",
        "--no-ahead-behind",
        "-z",
        "--untracked-files=all",
    ];
    Started::new(root, &args)
}

/// As [`head_and_clean`], for a `status` that was started before.
pub(crate) fn head_and_clean_of(status: Started) -> Result<(Option<String>, bool), HarnessError> {
    let (head, open) = status_of(status)?;
    Ok((head, open.is_empty()))
}

/// The `HEAD` commit and the path of each open edit, for a `status` that was started before.
pub(crate) fn status_of(status: Started) -> Result<(Option<String>, Vec<PathBuf>), HarnessError> {
    let text = status.text()?;
    let mut fields = text.split_terminator('\0');
    let (mut head, mut open) = (None, Vec::new());
    while let Some(field) = fields.next() {
        let (kind, rest) = field.split_once(' ').unwrap_or_default();
        // How many fields stand before the path.
        let before = match kind {
            "#" => {
                let id = rest.strip_prefix("branch.oid ");
                head = head.or(id.filter(|id| is_object_id(id)).map(str::to_owned));
                continue;
            }
            "1" => 7,
            "2" => 8,
            "u" => 9,
            _ => 0,
        };
        open.extend(rest.splitn(before + 1, ' ').last().map(PathBuf::from));
        if kind == "2" {
            open.extend(fields.next().map(PathBuf::from));
        }
    }
    Ok((head, open))
}

/// The root of the main checkout of the repository at `root`, the parent of the shared
/// `.git` folder. A linked worktree answers with the checkout it was made from.
///
/// A submodule keeps its shared folder elsewhere, and its config names the checkout. A bare
/// repository has no main checkout: there the first worktree by path counts that is not below
/// `.worktrees`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, or the answer has no
/// parent folder.
pub fn main_checkout_of(root: &Path) -> Result<PathBuf, HarnessError> {
    let common = common_dir(root)?;
    // A bare repository has no index.
    let is_far = common.file_name().is_none_or(|name| name != ".git");
    if (is_far || !common.join("index").exists())
        && let Some(checkout) = checkout_of_far_git(root, &common)?
    {
        return Ok(checkout);
    }
    common.parent().map(PathBuf::from).ok_or_else(|| {
        environment(format!(
            "git common dir has no parent: {}",
            common.display()
        ))
    })
}

/// The main checkout when the shared folder `common` does not stand in it.
fn checkout_of_far_git(root: &Path, common: &Path) -> Result<Option<PathBuf>, HarnessError> {
    let top = run(root, &["rev-parse", "--show-toplevel"])?;
    if top.status.success() && own_dir(root)? == common {
        let top = String::from_utf8_lossy(&top.stdout);
        return Ok(Some(PathBuf::from(top.trim_end_matches(['\n', '\r']))));
    }
    let named = run(common, &["config", "core.worktree"])?;
    let place = String::from_utf8_lossy(&named.stdout);
    let place = common.join(place.trim_end_matches(['\n', '\r']));
    if named.status.success()
        && let Ok(checkout) = place.canonicalize()
    {
        return Ok(Some(checkout));
    }
    let is_task = |path: &Path| {
        let mut parts = path.components();
        parts.any(|part| part.as_os_str() == crate::workspace::WORKTREES)
    };
    let found = worktree::worktrees(root)?.into_iter();
    let checkouts = found
        .filter(|(label, path)| label != "(bare)" && !is_task(path) && path.join(".git").exists());
    Ok(checkouts.map(|(_, path)| path).min())
}

/// The checkout that this process works in and its shared `.git` folder, which stays the same.
static COMMON_DIR: std::sync::OnceLock<(PathBuf, PathBuf)> = std::sync::OnceLock::new();

/// Keeps the answer of [`crate::repo::toplevel`] for [`main_checkout_of`].
pub(crate) fn remember_common_dir(root: &Path, common: &str) {
    COMMON_DIR.get_or_init(|| (root.to_owned(), PathBuf::from(common)));
}

/// The checkout that [`remember_common_dir`] has, without a start of Git.
pub(crate) fn known_checkout() -> Option<PathBuf> {
    COMMON_DIR.get().map(|(root, _)| root.clone())
}

/// The `.git` folder that all worktrees of the repository at `root` share.
fn common_dir(root: &Path) -> Result<PathBuf, HarnessError> {
    if let Some((_, common)) = COMMON_DIR.get().filter(|(of, _)| of == root) {
        return Ok(common.clone());
    }
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let text = run_ok(root, &args)?;
    Ok(PathBuf::from(text.trim_end_matches(['\n', '\r'])))
}

/// The Git folder of the checkout at `root` and the one that all its worktrees share, without a
/// start of Git. `None` when no `.git` stands at `root`.
pub(crate) fn folders(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let at = root.join(".git");
    if at.is_dir() {
        return Some((at.clone(), at));
    }
    let text = std::fs::read_to_string(&at).ok()?;
    let own = root.join(text.strip_prefix("gitdir: ")?.trim_end());
    let shared = std::fs::read_to_string(own.join("commondir"));
    // A submodule has no such file: its folder is its own.
    let shared = shared.map_or_else(|_| own.clone(), |name| own.join(name.trim_end()));
    Some((own, shared))
}

/// The Git folder of the one checkout at `root`.
pub(crate) fn own_dir(root: &Path) -> Result<PathBuf, HarnessError> {
    let text = run_ok(root, &["rev-parse", "--absolute-git-dir"])?;
    Ok(PathBuf::from(text.trim_end_matches(['\n', '\r'])))
}

/// Waits until no other `workon` changes the worktrees of the repository at `root`, and keeps
/// others out until the file closes.
pub(crate) fn lock_worktrees(root: &Path) -> Result<std::fs::File, HarnessError> {
    let path = common_dir(root)?.join("harness-workon.lock");
    let made = std::fs::File::create(&path).and_then(|file| file.lock().map(|()| file));
    made.map_err(|error| environment(format!("cannot lock {}: {error}", path.display())))
}

/// The comment string of commit messages: `core.commentString`, else `core.commentChar`, as
/// git reads them. `None` when neither is set.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn comment_string(root: &Path) -> Result<Option<String>, HarnessError> {
    for key in ["core.commentString", "core.commentChar"] {
        let output = run(root, &["config", "--get", key])?;
        let value = String::from_utf8_lossy(&output.stdout)
            .trim_end_matches(['\n', '\r'])
            .to_owned();
        if output.status.success() && !value.is_empty() {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

/// The object ID of git's empty tree (SHA-1 repositories): the base of a first run, which
/// counts every file as changed (ruling R-16).
pub const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// The object ID of git's empty tree in a SHA-256 repository. [`changed_files`] reads
/// [`EMPTY_TREE`] as the empty tree of the repository's own object format.
pub const EMPTY_TREE_SHA256: &str =
    "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321";

/// The changed paths of the checkout at `root`, relative to it.
///
/// - [`Changes::Staged`]: the staged paths only, index against `HEAD`. `base` is not read.
/// - [`Changes::WorkingTree`] with `base: Some(rev)`: the working tree against `rev`, plus
///   untracked files that are not ignored. Committed and uncommitted changes both count.
/// - [`Changes::WorkingTree`] with `base: None`: the working tree against `HEAD`, plus
///   untracked files. With no commit yet, every tracked file, plus untracked files.
///
/// A deleted path is listed too, so a check that opens a changed file must allow it to be gone.
/// Renames show as a delete and an add.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `base` that starts with `-`.
pub fn changed_files(
    root: &Path,
    base: Option<&str>,
    changes: Changes,
) -> Result<Vec<PathBuf>, HarnessError> {
    changes_with_index(root, base, changes, Index::Keep)
}

/// Verification already materialized the hook's index in the selected checkout.
/// A relative hook path in a private copy would read a second, empty index.
pub(crate) fn checkout_changes(
    root: &Path,
    base: Option<&str>,
    changes: Changes,
) -> Result<Vec<PathBuf>, HarnessError> {
    changes_with_index(root, base, changes, Index::Drop)
}

fn changes_with_index(
    root: &Path,
    base: Option<&str>,
    changes: Changes,
    index: Index,
) -> Result<Vec<PathBuf>, HarnessError> {
    let diff = ["diff", "--name-only", "-z", "--no-renames"];
    let mut found = BTreeSet::new();
    if changes == Changes::Staged {
        let args = [&diff[..], &["--cached", "--"]].concat();
        let text = output_text(root, &args, &run_with(root, &args, index)?)?;
        found.extend(paths(&text));
        return Ok(found.into_iter().collect());
    }
    // Without this, a new file in a submodule is no change.
    let diff = [&diff[..], &["--ignore-submodules=none"]].concat();
    let rev = base.unwrap_or("HEAD");
    reject_option(rev)?;
    let rev = if rev == EMPTY_TREE {
        empty_tree(root)?
    } else {
        rev
    };
    let args = [&diff[..], &[rev, "--"]].concat();
    // The two questions do not depend on each other, so Git answers them at the same time.
    let untracked = Started::new(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    let output = run(root, &args)?;
    let is_unborn = base.is_none() && !output.status.success() && resolve(root, "HEAD")?.is_none();
    let text = if is_unborn {
        run_ok(root, &["ls-files", "-z"])?
    } else {
        output_text(root, &args, &output)?
    };
    found.extend(paths(&text));
    found.extend(paths(&untracked.text()?));
    Ok(found.into_iter().collect())
}

/// Each file that git ignores in the checkout at `root`, without the data of jj. A folder that is
/// ignored as a whole is one path.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git fails.
pub fn ignored(root: &Path) -> Result<Vec<PathBuf>, HarnessError> {
    ignored_of(start_ignored(root)?)
}

/// Asks what [`ignored_of`] answers.
pub(crate) fn start_ignored(root: &Path) -> Result<Started, HarnessError> {
    let list = [
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
    ];
    Started::new(root, &list)
}

/// As [`ignored`], for a list that was started before.
pub(crate) fn ignored_of(listed: Started) -> Result<Vec<PathBuf>, HarnessError> {
    let found = listed.text()?;
    Ok(paths(&found)
        .filter(|path| !path.starts_with(".jj"))
        .collect())
}

/// The harness files that [`show`] read at a full commit ID: checkout, commit, path and answer.
type KeptFiles = Vec<(PathBuf, String, String, Option<String>)>;

/// Several checks ask for the same few files of the merge base. A full commit ID always names the
/// same text, a branch does not. An error is never kept.
static KEPT_FILES: std::sync::Mutex<KeptFiles> = std::sync::Mutex::new(Vec::new());

/// The text of `path` at `rev`, or `None` when `rev` has no such path.
///
/// Bytes that are not UTF-8 are replaced.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or `rev` names no commit, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn show(root: &Path, rev: &str, path: &str) -> Result<Option<String>, HarnessError> {
    if !is_object_id(rev) || !path.starts_with("harness/") {
        return read_at(root, rev, path);
    }
    // The lock is not held during the read, so two checks at once can both ask Git.
    let is_same = |(at, commit, file, _): &&(PathBuf, String, String, Option<String>)| {
        at == root && commit == rev && file == path
    };
    if let Some((.., text)) = kept_files().iter().find(is_same) {
        return Ok(text.clone());
    }
    let text = read_at(root, rev, path)?;
    kept_files().push((
        root.to_owned(),
        rev.to_owned(),
        path.to_owned(),
        text.clone(),
    ));
    Ok(text)
}

/// The list is only added to, so it is whole even after a panic of another thread.
fn kept_files() -> std::sync::MutexGuard<'static, KeptFiles> {
    KEPT_FILES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// [`show`] by Git.
fn read_at(root: &Path, rev: &str, path: &str) -> Result<Option<String>, HarnessError> {
    reject_option(rev)?;
    let object = format!("{rev}^{{commit}}:{path}");
    let kept = reader::file(root, object.clone());
    if let Some(reader::Answer::Object { text, .. }) = kept {
        return Ok(Some(String::from_utf8_lossy(&text).into_owned()));
    }
    // Read first: a present file needs no other call.
    let read = ["cat-file", "blob", &object];
    let mut output = match kept {
        Some(_) => None,
        None => Some(run(root, &read)?),
    };
    if output.as_ref().is_none_or(|own| !own.status.success()) {
        // One call says both that the commit is there and that the path is not.
        let commit = format!("{rev}^{{commit}}");
        let mut list = vec!["ls-tree", "--full-tree", "--name-only", &commit, "--", path];
        // Projects often lack both optional settings files. At a fixed commit,
        // one empty listing proves both absences. Never infer a missing file
        // from a failed blob read alone.
        let pair = path == "harness/measures.toml" && is_object_id(rev);
        let declared = "harness/declared.toml";
        if pair {
            list.push(declared);
        }
        let listed = run(root, &list)?;
        if listed.status.success() && listed.stdout.is_empty() {
            if pair {
                kept_files().push((root.to_owned(), rev.to_owned(), declared.to_owned(), None));
            }
            return Ok(None);
        }
        if pair && listed.status.success() && listed.stdout == b"harness/declared.toml\n" {
            return Ok(None);
        }
        if !listed.status.success() && resolve(root, rev)?.is_none() {
            return Err(environment(format!(
                "`{rev}` names no commit in {}",
                root.display()
            )));
        }
    }
    let output = match output.take() {
        Some(output) => output,
        None => run(root, &read)?,
    };
    output_text(root, &read, &output).map(Some)
}

/// The old name of each file that the change since `base` renamed, by its new name. It compares
/// the working files, because jj puts a new file into the index without its content. Git knows
/// no rename before `git add`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `base` that starts with `-`.
pub(crate) fn renames(root: &Path, base: &str) -> Result<BTreeMap<PathBuf, PathBuf>, HarnessError> {
    reject_option(base)?;
    let only_renames = [
        "diff",
        "--name-status",
        "-z",
        "--find-renames",
        "--diff-filter=R",
    ];
    let text = run_ok(root, &[&only_renames[..], &[base, "--"]].concat())?;
    // Each record is a status, the old name and the new name.
    let fields: Vec<&str> = text.split('\0').collect();
    let (records, _) = fields.as_chunks::<3>();
    let pair = |[_, old, new]: &[&str; 3]| (PathBuf::from(new), PathBuf::from(old));
    Ok(records.iter().map(pair).collect())
}

/// The ID of the file or folder `path` at `rev`, `None` when `rev` has none.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or `rev` is no commit here.
pub(crate) fn object_at(
    root: &Path,
    rev: &str,
    path: &str,
) -> Result<Option<String>, HarnessError> {
    reject_option(rev)?;
    let line = run_ok(root, &["ls-tree", rev, "--", path])?;
    Ok(line.split_whitespace().nth(2).map(str::to_owned))
}

/// True when the commit `rev` holds `path`, by `git cat-file -e <rev>:<path>`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Usage`] for
/// a `rev` that starts with `-`.
pub fn has_path(root: &Path, rev: &str, path: &str) -> Result<bool, HarnessError> {
    reject_option(rev)?;
    let object = format!("{rev}:{path}");
    Ok(run(root, &["cat-file", "-e", &object])?.status.success())
}

/// Build a literal path query. Reject revisions that start with a dash.
/// A successful query with empty output means the path is absent.
pub(crate) fn tree_path_command(
    root: &Path,
    rev: &str,
    path: &str,
) -> Result<Command, HarnessError> {
    reject_option(rev)?;
    let mut list = command(root, Index::Drop);
    list.env("GIT_LITERAL_PATHSPECS", "1")
        .env_remove("GIT_GLOB_PATHSPECS")
        .env_remove("GIT_ICASE_PATHSPECS")
        .env_remove("GIT_NOGLOB_PATHSPECS")
        .args(["ls-tree", "-z", "--name-only", rev, "--", path]);
    Ok(list)
}

/// Every path the index of the checkout at `root` tracks, by `git ls-files -z`, with the case
/// the index holds. A root with no git repository at or above it tracks nothing.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, or fails for any other reason,
/// such as a broken `.git` file.
pub fn tracked_files(root: &Path) -> Result<BTreeSet<PathBuf>, HarnessError> {
    tracked_in_folders(root, std::iter::empty())
}

/// Each tracked file with its mode and ID, and the name of each new file that git does not ignore,
/// as `git ls-files -s -o -z` prints them.
pub(crate) fn index_and_new(root: &Path) -> Result<Vec<u8>, HarnessError> {
    let args = ["ls-files", "-s", "-o", "--exclude-standard", "-z"];
    let output = run(root, &args)?;
    output_text(root, &args, &output)?;
    Ok(output.stdout)
}

/// True when git tracks `path` or a file in it. False for a path outside the checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn tracks(root: &Path, path: &str) -> Result<bool, HarnessError> {
    let output = run(root, &["ls-files", "-z", "--", path])?;
    Ok(output.status.success() && !output.stdout.is_empty())
}

/// Limit the index output to the named folders and their contents at any depth.
/// Use only fixed ASCII folder names from the packs. No names means the full index.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] on Git failure. Outside a repository the set is empty.
pub(crate) fn tracked_in_folders(
    root: &Path,
    names: impl Iterator<Item = &'static str>,
) -> Result<BTreeSet<PathBuf>, HarnessError> {
    let output = git_output(&mut index_command(root, names))?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() && stderr.contains("not a git repository (or any") {
        return Ok(BTreeSet::new());
    }
    let text = output_text(root, &["ls-files", "-z", "--"], &output)?;
    Ok(paths(&text).collect())
}

/// Prepare the same index query for an ordinary read or a timed check.
pub(crate) fn index_command(root: &Path, names: impl Iterator<Item = &'static str>) -> Command {
    let args = ["ls-files", "-z", "--"];
    let mut list = command(root, Index::Drop);
    allow_patterns(&mut list).args(args);
    for name in names {
        list.arg(format!(":(glob,icase)**/{name}"))
            .arg(format!(":(glob,icase)**/{name}/**"));
    }
    list
}

/// The ignore rule that matches `path`, by `git check-ignore -v --no-index`. `None` when no
/// rule matches.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn ignore_rule(root: &Path, path: &str) -> Result<Option<IgnoreRule>, HarnessError> {
    let output = run(root, &["check-ignore", "-v", "--no-index", "--", path])?;
    if !output.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let Some((rule, _)) = text.lines().next().and_then(|line| line.split_once('\t')) else {
        return Ok(None);
    };
    let mut parts = rule.splitn(3, ':');
    let (Some(source), Some(line), Some(pattern)) = (parts.next(), parts.next(), parts.next())
    else {
        return Ok(None);
    };
    Ok(Some(IgnoreRule {
        source: PathBuf::from(source),
        line: line.parse().ok(),
        pattern: pattern.to_owned(),
    }))
}

/// Every file path in the tree of `rev`, relative to the root.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn files_at(root: &Path, rev: &str) -> Result<BTreeSet<PathBuf>, HarnessError> {
    reject_option(rev)?;
    let text = run_ok(root, &["ls-tree", "-r", "-z", "--name-only", rev])?;
    Ok(paths(&text).collect())
}

/// The commits on `HEAD` that `base` does not hold, oldest first.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `base` that starts with `-`.
pub fn commits(root: &Path, base: &str) -> Result<Vec<Commit>, HarnessError> {
    commits_to(root, base, "HEAD")
}

/// The commits on `tip` that `base` does not hold, oldest first.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `base` or `tip` that starts with `-`.
pub fn commits_to(root: &Path, base: &str, tip: &str) -> Result<Vec<Commit>, HarnessError> {
    reject_option(base)?;
    reject_option(tip)?;
    let range = format!("{base}..{tip}");
    // Read the range in one walk. The final %n preserves the newline that
    // `git log -1 --format=%B` added after each full message.
    let text = run_ok(
        root,
        &[
            "log",
            "--reverse",
            "--no-show-signature",
            "--no-notes",
            "--no-color",
            "--encoding=UTF-8",
            "--format=%x00%H%x00%P%x00%B%n",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-diff-merges",
            "--root",
            &range,
            "--",
        ],
    )?;
    parse_history(&text)
}

/// The messages of the last `count` commits up to `HEAD`, newest first.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or `HEAD` has no commit.
pub(crate) fn last_messages(root: &Path, count: usize) -> Result<Vec<String>, HarnessError> {
    let count = format!("--max-count={count}");
    let plain = ["--no-show-signature", "--encoding=UTF-8", "--format=%B"];
    let text = run_ok(root, &[&["log", "-z", &count][..], &plain[..]].concat())?;
    Ok(text.split('\0').map(str::to_owned).collect())
}

/// Each NUL-delimited record starts with an empty field, then a commit ID,
/// parents, message and zero or more paths. Only the first path has a separator
/// newline. A path itself can start with a newline but can never be empty.
fn parse_history(text: &str) -> Result<Vec<Commit>, HarnessError> {
    let malformed = || environment("git log returned an invalid commit record".to_owned());
    if !text.is_empty() && !text.ends_with('\0') {
        return Err(malformed());
    }
    let mut fields = text.split_terminator('\0').peekable();
    let mut found = Vec::new();
    while let Some(marker) = fields.next() {
        let sha = fields.next().ok_or_else(malformed)?;
        let parent_ids = fields.next().ok_or_else(malformed)?;
        let message = fields.next().ok_or_else(malformed)?;
        if !marker.is_empty() || !is_object_id(sha) || !message.ends_with('\n') {
            return Err(malformed());
        }
        let mut parents = Vec::new();
        for id in parent_ids.split_whitespace() {
            if id.len() != sha.len() || !is_object_id(id) {
                return Err(malformed());
            }
            parents.push(id.to_owned());
        }
        let mut files = Vec::new();
        while let Some(path) = fields.next_if(|field| !field.is_empty()) {
            let path = if files.is_empty() {
                path.strip_prefix('\n')
                    .filter(|p| !p.is_empty())
                    .ok_or_else(malformed)?
            } else {
                path
            };
            files.push(PathBuf::from(path));
        }
        found.push(Commit {
            sha: sha.to_owned(),
            parents,
            message: message.to_owned(),
            files,
            updated: None,
        });
    }
    Ok(found)
}

/// The path as text for a git argument. A path that is not UTF-8 is an error.
fn path_arg(path: &Path) -> Result<&str, HarnessError> {
    path.to_str()
        .ok_or_else(|| environment(format!("{} is not a UTF-8 path", path.display())))
}

/// Adds a linked worktree at `path` with a detached `HEAD` at `rev`. No hook runs.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn worktree_add(root: &Path, path: &Path, rev: &str) -> Result<(), HarnessError> {
    reject_option(rev)?;
    let path = path_arg(path)?;
    run_hookless_ok(root, &["worktree", "add", "--quiet", "--detach", path, rev]).map(drop)
}

/// The flags of [`neutral_flags`], plus `core.symlinks=true` and `core.eol=lf`. The export
/// and its re-hash pass them, so a link is written as a link and no line end is changed.
fn export_flags() -> Vec<String> {
    let mut flags = neutral_flags();
    for pair in ["core.symlinks=true", "core.eol=lf"] {
        flags.extend(["-c".to_owned(), pair.to_owned()]);
    }
    flags
}

/// Adds a linked worktree at `path` with a detached `HEAD` at `rev`, as [`worktree_add`]
/// does, with the neutral `-c` flags plus `core.symlinks=true` and `core.eol=lf`. So no
/// attributes file or line end setting of the repository applies during the checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn worktree_add_neutral(root: &Path, path: &Path, rev: &str) -> Result<(), HarnessError> {
    reject_option(rev)?;
    let path = path_arg(path)?;
    let flags = export_flags();
    let mut args: Vec<&str> = flags.iter().map(String::as_str).collect();
    args.extend(["worktree", "add", "--quiet", "--detach", path, rev]);
    run_hookless_ok(root, &args).map(drop)
}

/// Reserve a private path atomically. The suffix alone cannot guarantee
/// ownership on a volume shared between workers.
pub(crate) fn reserve_checkout(prefix: &Path) -> std::io::Result<PathBuf> {
    let id = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = prefix.with_added_extension(format!("{id}-{stamp}"));
    reserve_directory(&dir)?;
    Ok(dir)
}

/// Claim an absent directory. Never take over an existing directory, even an empty one.
pub(crate) fn reserve_directory(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

/// Remove just the caller's disposable checkout. A repository-wide prune can
/// drop the registration of an unrelated worktree on an unavailable volume.
pub(crate) fn remove_checkout(root: &Path, path: &Path) -> Result<(), HarnessError> {
    let text = path_arg(path)?;
    run_hookless_ok(root, &["worktree", "remove", "--force", text]).map(drop)
}

/// A missing marker means Git setup can come later. If a marker exists,
/// require an empty prefix inside a worktree. An incomplete `.git` folder
/// can still make Git resolve the parent repository.
pub(crate) fn is_checkout_root(root: &Path) -> Result<bool, HarnessError> {
    match std::fs::symlink_metadata(root.join(".git")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(environment(format!("cannot inspect `.git`: {error}"))),
        Ok(_) => {}
    }
    let output = run(
        root,
        &["rev-parse", "--show-prefix", "--is-inside-work-tree"],
    )?;
    if output.status.success() && output.stdout == b"\ntrue\n" {
        return Ok(true);
    }
    Err(HarnessError::Environment {
        what: "the folder has `.git` but Git did not confirm the checkout root".to_owned(),
        install: "check the repository with `git status` and finish Git setup before retrying"
            .to_owned(),
    })
}

#[cfg(test)]
pub(crate) mod tests;
