//! Git helpers for checks.
//!
//! Every function runs git as a program with an argument list, never through a shell, from the
//! given root. A revision that starts with `-` is refused, so git never reads it as an option.
//! Paths come back relative to the root, sorted and without repeats.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::exit::HarnessError;

pub(crate) mod blobs;
pub(crate) use blobs::ObjectId;
mod commit;
pub use commit::Commit;

mod ignore_rule;
pub(crate) mod staged;
pub mod worktree;
pub use ignore_rule::IgnoreRule;

/// The null device. A hooks path there holds no hook.
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";
#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";

/// Variables that would point git at another repository than the one at the root, or at
/// attributes from another tree than the checkout's own.
const REPO_VARIABLES: &[&str] = &["GIT_DIR", "GIT_WORK_TREE", "GIT_ATTR_SOURCE"];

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
    let mut command = Command::new("git");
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
/// Replace objects are off for every call. A `git replace` keeps the SHA of a commit and
/// shows another tree, so with them on a SHA no longer names its content.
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
    command.env("GIT_NO_REPLACE_OBJECTS", "1");
    command
}

/// The `-c` flags that turn off each config setting that can run a program or change file
/// content during a checkout or an add: hooks, `core.fsmonitor`, the attributes file, line
/// end conversion, the untracked cache, sparse checkout and submodule recursion.
fn neutral_flags() -> Vec<String> {
    [
        format!("core.hooksPath={NULL_DEVICE}"),
        "core.fsmonitor=false".to_owned(),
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

fn git_output(command: &mut Command) -> Result<Output, HarnessError> {
    command.output().map_err(|error| start_error(&error))
}

/// Describe a Git process that could not start.
pub(crate) fn start_error(error: &std::io::Error) -> HarnessError {
    environment(format!("git did not run: {error}"))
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
    if rev.is_empty() || rev.starts_with('-') {
        return Err(HarnessError::Usage(format!(
            "`{rev}` is not a revision; give a branch name or a commit SHA"
        )));
    }
    Ok(())
}

/// The commit SHA that `rev` names, or `None` when it names no commit.
fn resolve(root: &Path, rev: &str) -> Result<Option<String>, HarnessError> {
    let spec = format!("{rev}^{{commit}}");
    let output = run(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((output.status.success() && !sha.is_empty()).then_some(sha))
}

/// How many parents `sha` has.
fn parent_count(root: &Path, sha: &str) -> Result<usize, HarnessError> {
    let text = run_ok(root, &["rev-list", "--parents", "-n", "1", sha])?;
    Ok(text.split_whitespace().count().saturating_sub(1))
}

/// Check the exact preview and both parents, then prove that the base is
/// still on the target branch. Compare event commit IDs to Git output.
pub(crate) fn preview_target(
    root: &Path,
    branch: &str,
    preview: &str,
    base: &str,
    head: &str,
) -> Result<Option<ObjectId>, HarnessError> {
    let parents = run_ok(root, &["rev-list", "--parents", "-n", "1", "HEAD"])?;
    if !parents.split_whitespace().eq([preview, base, head]) {
        return Ok(None);
    }
    let Some(tip) = branch_tip(root, branch)? else {
        return Ok(None);
    };
    if tip.as_str() == base {
        return Ok(Some(tip));
    }
    let output = run(root, &["merge-base", "--is-ancestor", base, tip.as_str()])?;
    match output.status.code() {
        Some(0) => Ok(Some(tip)),
        Some(1) => Ok(None),
        _ => Err(environment(
            "git could not check the preview history".to_owned(),
        )),
    }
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
    let target = branch_tip(root, default_branch)?;
    merge_base_at(root, target.as_ref())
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
    let Some(head) = head_id(root)? else {
        return Ok(None);
    };
    Ok(merge_base_between(root, &head, target)?.map(|base| base.as_str().to_owned()))
}

pub(crate) fn head_id(root: &Path) -> Result<Option<ObjectId>, HarnessError> {
    resolve(root, "HEAD")?
        .map(|sha| {
            ObjectId::parse(&sha).ok_or_else(|| environment("invalid HEAD commit ID".to_owned()))
        })
        .transpose()
}

/// Compare two resolved commits even if a ref changes during the query.
pub(crate) fn merge_base_between(
    root: &Path,
    head: &ObjectId,
    target: Option<&ObjectId>,
) -> Result<Option<ObjectId>, HarnessError> {
    let Some(target) = target else {
        return Ok(None);
    };
    if parent_count(root, head.as_str())? == 0 {
        return Ok(None);
    }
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
    for name in [
        format!("refs/remotes/origin/{default_branch}"),
        format!("refs/heads/{default_branch}"),
    ] {
        if let Some(sha) = resolve(root, &name)? {
            return Ok(Some(sha));
        }
    }
    Ok(None)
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

/// True when `refs/tags/<name>` exists in the repository at `root`. A name that git would read
/// as an option, or one git cannot run for, names no tag.
#[must_use]
pub fn tag_exists(root: &Path, name: &str) -> bool {
    ref_exists(root, &format!("refs/tags/{name}"))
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

/// The value of `git config init.defaultBranch` at `root`, when it is set.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn init_default_branch(root: &Path) -> Result<Option<String>, HarnessError> {
    let output = run(root, &["config", "--get", "init.defaultBranch"])?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((output.status.success() && !value.is_empty()).then_some(value))
}

/// The default branch that judges a change at `root`, from git alone (review finding 7):
/// `origin/HEAD`, else the first branch that exists of `init.defaultBranch`, `main` and
/// `master`, else `main`. No file of the working tree names it, so a branch cannot point the
/// merge base at itself. **Proposed** (R-63).
#[must_use]
pub fn trusted_default_branch(root: &Path) -> String {
    if let Ok(Some(head)) = origin_head(root) {
        return head;
    }
    let configured = init_default_branch(root).ok().flatten();
    configured
        .into_iter()
        .chain(["main".to_owned(), "master".to_owned()])
        .find(|name| branch_exists(root, name))
        .unwrap_or_else(|| "main".to_owned())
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

/// The branch `HEAD` is on, or `None` for a detached `HEAD`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn current_branch(root: &Path) -> Result<Option<String>, HarnessError> {
    let output = run(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    Ok((output.status.success() && !name.is_empty()).then_some(name))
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
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            "--",
        ],
    )
}

/// The text of `git diff <base> <head>`: the commit `head` against `base`, with no working tree
/// change. The flags are those of [`diff`].
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a revision that starts with `-`.
pub fn diff_commits(root: &Path, base: &str, head: &str) -> Result<String, HarnessError> {
    reject_option(base)?;
    reject_option(head)?;
    run_ok(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
            head,
            "--",
        ],
    )
}

/// The paths the commit `head` changed against `base`, with no working tree change. A deleted
/// path is listed too.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a revision that starts with `-`.
pub fn changed_commits(root: &Path, base: &str, head: &str) -> Result<Vec<PathBuf>, HarnessError> {
    reject_option(base)?;
    reject_option(head)?;
    let text = run_ok(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            base,
            head,
            "--",
        ],
    )?;
    Ok(paths(&text).collect::<BTreeSet<_>>().into_iter().collect())
}

/// The paths of the change a `git commit` is about to make: `git diff --cached --name-only`.
/// Empty when git fails or nothing is staged. For `--amend` this is the staged change only: the
/// `commit-msg` hook cannot tell an amend from a new commit, so the paths of `HEAD` are not
/// added.
#[must_use]
pub fn staged_paths(root: &Path) -> Vec<PathBuf> {
    run_ok(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--",
        ],
    )
    .map_or_else(|_| Vec::new(), |text| paths(&text).collect())
}

/// True when the checkout at `root` has no staged, unstaged or untracked change, by
/// `git status --porcelain`. An ignored file is not a change. So a file hidden by
/// `.git/info/exclude` or a global excludes file passes, even when the head commit needs it.
/// CI checks a clean clone, where no such file exists, so its `required` job is the backstop.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn is_clean(root: &Path) -> Result<bool, HarnessError> {
    let text = run_ok(
        root,
        &["status", "--porcelain", "-z", "--untracked-files=all"],
    )?;
    Ok(text.is_empty())
}

/// True when `path` in the checkout at `root` has no staged, unstaged or untracked change, by
/// `git status --porcelain -- <path>`. As in [`is_clean`], an ignored file is not a change.
/// The neutral `-c` flags keep hooks, `core.fsmonitor` and the attributes file off.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn is_clean_at(root: &Path, path: &str) -> Result<bool, HarnessError> {
    let flags = neutral_flags();
    let mut args: Vec<&str> = flags.iter().map(String::as_str).collect();
    args.extend([
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
        "--",
        path,
    ]);
    let text = run_ok(root, &args)?;
    Ok(text.is_empty())
}

/// The tree hash of the folder `path` at `rev`, by `git rev-parse <rev>:<path>`, or `None`
/// when `rev` holds no such folder.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run, and [`HarnessError::Usage`] for a
/// `rev` that starts with `-`.
pub fn tree_of(root: &Path, rev: &str, path: &str) -> Result<Option<String>, HarnessError> {
    object_of(root, rev, path, "tree")
}

/// The blob hash of the file `path` at `rev`, or `None` when `rev` holds no such file.
///
/// # Errors
///
/// As [`tree_of`].
pub fn blob_of(root: &Path, rev: &str, path: &str) -> Result<Option<String>, HarnessError> {
    object_of(root, rev, path, "blob")
}

/// The hash of `path` at `rev` when that object has the type `kind`.
fn object_of(
    root: &Path,
    rev: &str,
    path: &str,
    kind: &str,
) -> Result<Option<String>, HarnessError> {
    reject_option(rev)?;
    // Text after the colon is all path, so the object type is checked on its own.
    let spec = format!("{rev}:{path}");
    let output = run(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() || sha.is_empty() {
        return Ok(None);
    }
    let found = run(root, &["cat-file", "-t", &sha])?;
    let matches = found.status.success() && String::from_utf8_lossy(&found.stdout).trim() == kind;
    Ok(matches.then_some(sha))
}

/// The root of the main checkout of the repository at `root`, the parent of the shared
/// `.git` folder. A linked worktree answers with the checkout it was made from.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, or the answer has no
/// parent folder.
pub fn main_checkout_of(root: &Path) -> Result<PathBuf, HarnessError> {
    let text = run_ok(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let common = PathBuf::from(text.trim_end_matches(['\n', '\r']));
    common.parent().map(PathBuf::from).ok_or_else(|| {
        environment(format!(
            "git common dir has no parent: {}",
            common.display()
        ))
    })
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
    let text = match base {
        Some(rev) => {
            reject_option(rev)?;
            let rev = if rev == EMPTY_TREE {
                empty_tree(root)?
            } else {
                rev
            };
            run_ok(root, &[&diff[..], &[rev, "--"]].concat())?
        }
        None if resolve(root, "HEAD")?.is_some() => {
            run_ok(root, &[&diff[..], &["HEAD", "--"]].concat())?
        }
        None => run_ok(root, &["ls-files", "-z"])?,
    };
    found.extend(paths(&text));
    let untracked = run_ok(root, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    found.extend(paths(&untracked));
    Ok(found.into_iter().collect())
}

/// The text of `path` at `rev`, or `None` when `rev` has no such path.
///
/// Bytes that are not UTF-8 are replaced.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or `rev` names no commit, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn show(root: &Path, rev: &str, path: &str) -> Result<Option<String>, HarnessError> {
    reject_option(rev)?;
    let Some(sha) = resolve(root, rev)? else {
        return Err(environment(format!(
            "`{rev}` names no commit in {}",
            root.display()
        )));
    };
    let object = format!("{sha}:{path}");
    // Read first: a present file needs no separate presence check.
    let read = ["cat-file", "blob", &object];
    let output = run(root, &read)?;
    if !output.status.success() && !run(root, &["cat-file", "-e", &object])?.status.success() {
        return Ok(None);
    }
    output_text(root, &read, &output).map(Some)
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

/// Include HEAD and untracked paths in a single status query.
pub(crate) fn status_with_head(root: &Path) -> Command {
    let mut status = command(root, Index::Drop);
    status.args([
        "status",
        "--porcelain=v2",
        "--branch",
        "--no-ahead-behind",
        "-z",
        "--untracked-files=all",
    ]);
    status
}

/// Resolve the local commit under the caller's deadline.
pub(crate) fn head_command(root: &Path) -> Command {
    let mut head = command(root, Index::Drop);
    head.env("GIT_NO_LAZY_FETCH", "1")
        .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]);
    head
}

/// List the recursive tree in Git order with modes and NUL separators.
pub(crate) fn tree_records(root: &Path, commit: &str) -> Option<Command> {
    if !is_object_id(commit) {
        return None;
    }
    let mut list = command(root, Index::Drop);
    list.args(["ls-tree", "-r", "-z", "--full-tree", commit]);
    Some(list)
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
    list.args(args);
    // Inherited literal mode would turn the patterns into ordinary filenames.
    for name in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        list.env_remove(name);
    }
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
        let mut parents = 0_u8;
        for id in parent_ids.split_whitespace() {
            if id.len() != sha.len() || !is_object_id(id) {
                return Err(malformed());
            }
            parents = parents.saturating_add(1);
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
        });
    }
    Ok(found)
}

/// The path as text for a git argument. A path that is not UTF-8 is an error.
fn path_arg(path: &Path) -> Result<&str, HarnessError> {
    path.to_str()
        .ok_or_else(|| environment(format!("{} is not a UTF-8 path", path.display())))
}

/// Adds a linked worktree at `path` with a detached `HEAD` at `rev`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn worktree_add(root: &Path, path: &Path, rev: &str) -> Result<(), HarnessError> {
    reject_option(rev)?;
    let path = path_arg(path)?;
    run_ok(root, &["worktree", "add", "--quiet", "--detach", path, rev]).map(drop)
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
/// hook, `core.fsmonitor` program or attributes file of the repository runs or applies
/// during the checkout.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails, and
/// [`HarnessError::Usage`] for a `rev` that starts with `-`.
pub fn worktree_add_hookless(root: &Path, path: &Path, rev: &str) -> Result<(), HarnessError> {
    reject_option(rev)?;
    let path = path_arg(path)?;
    let flags = export_flags();
    let mut args: Vec<&str> = flags.iter().map(String::as_str).collect();
    args.extend(["worktree", "add", "--quiet", "--detach", path, rev]);
    run_ok(root, &args).map(drop)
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir(dir)?;
    Ok(())
}

/// Remove just the caller's disposable checkout. A repository-wide prune can
/// drop the registration of an unrelated worktree on an unavailable volume.
pub(crate) fn remove_checkout(root: &Path, path: &Path) -> Result<(), HarnessError> {
    let text = path_arg(path)?;
    run_ok(root, &["worktree", "remove", "--force", text]).map(drop)
}

/// Removes the linked worktree at `path`, with any change in it, and prunes its record.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn worktree_remove(root: &Path, path: &Path) -> Result<(), HarnessError> {
    if path.exists() {
        remove_checkout(root, path)?;
    } else {
        path_arg(path)?;
    }
    worktree_prune(root)
}

/// True when `root` is in a git repository.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn is_checkout(root: &Path) -> Result<bool, HarnessError> {
    Ok(run(root, &["rev-parse", "--git-dir"])?.status.success())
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

/// Where git runs the repository's own hooks from today, when that is not `wanted`: the
/// repository's `core.hooksPath`, else its hooks folder with the names of the hooks in it that
/// can run. `None` when it has no hooks.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run.
pub fn hooks_elsewhere(root: &Path, wanted: &str) -> Result<Option<String>, HarnessError> {
    let output = run(root, &["config", "--local", "--get", "core.hooksPath"])?;
    let set = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !set.is_empty() {
        return Ok((set.trim_end_matches('/') != wanted).then_some(set));
    }
    let folder = run_ok(root, &["rev-parse", "--git-common-dir"])?;
    let folder = Path::new(folder.trim()).join("hooks");
    let Ok(entries) = std::fs::read_dir(root.join(&folder)) else {
        return Ok(None);
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| can_run(&entry.path()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.ends_with(".sample"))
        .collect();
    names.sort();
    Ok((!names.is_empty()).then(|| format!("{} ({})", folder.display(), names.join(", "))))
}

/// True for a file that git would run as a hook.
fn can_run(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Sets `core.hooksPath` of the repository at `root` to `path`.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn set_hooks_path(root: &Path, path: &str) -> Result<(), HarnessError> {
    reject_option(path)?;
    run_ok(root, &["config", "core.hooksPath", path]).map(drop)
}

/// Prunes the record of each linked worktree whose folder is gone.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when git cannot run or fails.
pub fn worktree_prune(root: &Path) -> Result<(), HarnessError> {
    run_ok(root, &["worktree", "prune"]).map(drop)
}

#[cfg(test)]
mod tests;
