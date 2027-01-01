//! The `FilesTree` type.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime};

use super::{Index, Started, command, folders, status_of};

/// How far the clock of a file system can be behind that of the machine.
const LATE: Duration = Duration::from_millis(10);

/// Above this size nobody asks for the tree: Git writes a copy of each new file for it.
const BYTES: u64 = 64 << 20;

/// The ID of the Git tree that all files at the start of a run would make, open edits and new files
/// included. An ignored file does not count. A thread asks Git for it beside the run, and neither
/// the index nor the objects of the repository change.
///
/// Two states of a project have the same ID when their files are the same, so a record of a run can
/// say which state it checked.
#[derive(Debug)]
pub(crate) struct FilesTree {
    root: PathBuf,
    /// Before the first question.
    since: SystemTime,
    thread: Mutex<Option<JoinHandle<Answer>>>,
    answer: OnceLock<Answer>,
}

#[derive(Clone, Debug, Default)]
struct Answer {
    tree: Option<String>,
    head: Option<String>,
}

impl FilesTree {
    /// Starts the question. `scratch` is a folder of the run, and `changed` names the open edits.
    pub(crate) fn start(root: &Path, scratch: PathBuf, changed: &[PathBuf]) -> Self {
        let since = SystemTime::now();
        let own = root.to_path_buf();
        let changed = changed.to_vec();
        let ask = move || {
            let sizes = changed.iter().map(|path| own.join(path).symlink_metadata());
            let size: u64 = sizes.flatten().map(|meta| meta.len()).sum();
            let answer = Answer {
                tree: (size <= BYTES).then(|| tree_of(&own, &scratch)).flatten(),
                head: line_of(command(&own, Index::Drop).args(["rev-parse", "--verify", "HEAD"])),
            };
            // What stays goes with the folder of the run.
            let _ignored = std::fs::remove_dir_all(&scratch).is_ok();
            answer
        };
        Self {
            root: root.to_path_buf(),
            since,
            thread: Mutex::new(std::thread::Builder::new().spawn(ask).ok()),
            answer: OnceLock::new(),
        }
    }

    fn answer(&self) -> &Answer {
        self.answer.get_or_init(|| {
            let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
            let thread = thread.take();
            thread.and_then(|own| own.join().ok()).unwrap_or_default()
        })
    }

    /// The tree at the start. `None` when Git could not make one.
    pub(crate) fn at_start(&self) -> Option<&str> {
        self.answer().tree.as_deref()
    }

    /// The `HEAD` commit when no edit is open, and the tree when no file changed since the start.
    /// `status` was asked after the last step.
    pub(crate) fn at_end(&self, status: Started) -> (Option<String>, Option<String>) {
        let Ok((head, open)) = status_of(status) else {
            return (None, None);
        };
        let is_same = head == self.answer().head && !open.iter().any(|path| self.is_new(path));
        let tree = self.at_start().filter(|_| is_same).map(str::to_owned);
        (head.filter(|_| open.is_empty()), tree)
    }

    /// Whether the file at `path` was written, or taken away, since the start.
    fn is_new(&self, path: &Path) -> bool {
        let full = self.root.join(path);
        // A file that is gone leaves its time in the folder.
        let found = full.ancestors().find_map(|own| {
            let meta = own.symlink_metadata().ok()?;
            Some((own == full, meta))
        });
        let Some((is_there, meta)) = found else {
            return true;
        };
        let start = self.since.checked_sub(LATE).unwrap_or(self.since);
        let written = meta.modified().is_ok_and(|time| time >= start);
        written || (is_there && inode_time(&meta) >= start)
    }
}

/// No Git outlives the run, also when a fault ends it early.
impl Drop for FilesTree {
    fn drop(&mut self) {
        self.answer();
    }
}

/// The time at which the entry of a file changed. No program can set it back.
fn inode_time(meta: &std::fs::Metadata) -> SystemTime {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = u64::try_from(meta.ctime()).unwrap_or_default();
    let nanos = u32::try_from(meta.ctime_nsec()).unwrap_or_default();
    SystemTime::UNIX_EPOCH + Duration::new(seconds, nanos)
}

/// Asks Git with a copy of the index and a folder of its own for new objects.
fn tree_of(root: &Path, scratch: &Path) -> Option<String> {
    let (own, shared) = folders(root)?;
    let objects = shared.join("objects").canonicalize().ok()?;
    // It would end the name in the list that Git reads.
    if objects.as_os_str().as_encoded_bytes().contains(&b':') {
        return None;
    }
    std::fs::create_dir_all(scratch).ok()?;
    let index = scratch.join("index");
    let old = own.join("index");
    if old.exists() {
        std::fs::copy(old, &index).ok()?;
    }
    let ask = |args: &[&str]| {
        let mut git = command(root, Index::Keep);
        let settings: [(&str, OsString); 3] = [
            ("GIT_INDEX_FILE", index.clone().into()),
            ("GIT_OBJECT_DIRECTORY", scratch.join("objects").into()),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.clone().into()),
        ];
        git.envs(settings).args(args);
        git
    };
    std::fs::create_dir_all(scratch.join("objects")).ok()?;
    line_of(&mut ask(&["-c", "core.safecrlf=false", "add", "--all"]))?;
    line_of(&mut ask(&["write-tree"]))
}

/// What the command prints, or `None` when it fails.
fn line_of(git: &mut std::process::Command) -> Option<String> {
    let output = crate::launch::output(git)
        .ok()
        .filter(|output| output.status.success())?;
    Some(String::from_utf8(output.stdout).ok()?.trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{Fixture, files_below};
    use crate::git::start_status;

    fn tree(fixture: &Fixture, changed: &[PathBuf]) -> FilesTree {
        FilesTree::start(fixture.root(), fixture.root().join(".out/tree"), changed)
    }

    fn project(name: &str) -> Fixture {
        let fixture = Fixture::new(name);
        fixture.write(".gitignore", ".out/\n");
        fixture.write("a.txt", "one\n");
        fixture.write("b/c.txt", "two\n");
        fixture.git_init();
        fixture.commit("start");
        fixture
    }

    fn id(fixture: &Fixture, spec: &str) -> String {
        fixture.git(&["rev-parse", spec]).trim().to_owned()
    }

    /// The same files have the same ID before and after their commit, and the question leaves no
    /// trace in the repository.
    #[test]
    fn the_tree_of_open_edits_is_that_of_their_commit() {
        let fixture = project("files_tree_edits");
        let clean = tree(&fixture, &[]);
        assert_eq!(clean.at_start(), Some(&*id(&fixture, "HEAD^{tree}")));
        fixture.write("a.txt", "other\n");
        fixture.write("new.txt", "new\n");
        std::fs::remove_file(fixture.root().join("b/c.txt")).unwrap();
        let git = fixture.root().join(".git");
        let before = files_below(&git);
        let open = tree(&fixture, &[]);
        let open = open.at_start().unwrap().to_owned();
        assert_eq!(files_below(&git), before);
        assert!(!fixture.root().join(".out/tree").exists());
        // An ignored file is no part of the project.
        fixture.write(".out/x", "x\n");
        assert_eq!(tree(&fixture, &[]).at_start(), Some(&*open));
        fixture.commit("edits");
        assert_eq!(open, id(&fixture, "HEAD^{tree}"));
    }

    #[test]
    fn a_change_during_the_run_leaves_no_tree() {
        let fixture = project("files_tree_during");
        fixture.write("a.txt", "open\n");
        std::thread::sleep(LATE * 3);
        let now = |own: &FilesTree| {
            let status = start_status(fixture.root()).unwrap();
            own.at_end(status).1
        };
        let own = tree(&fixture, &[]);
        assert!(now(&own).is_some());
        // The same bytes at a later time are a change too: a test can write what it reads.
        fixture.write("a.txt", "open\n");
        assert_eq!(now(&own), None);
        std::thread::sleep(LATE * 3);
        let second = tree(&fixture, &[]);
        assert!(now(&second).is_some());
        std::fs::remove_file(fixture.root().join("b/c.txt")).unwrap();
        assert_eq!(now(&second), None);
        std::thread::sleep(LATE * 3);
        let third = tree(&fixture, &[]);
        assert!(now(&third).is_some());
        fixture.commit("during");
        assert_eq!(now(&third), None);
    }

    #[test]
    fn a_tree_needs_git_and_no_large_new_file() {
        let fixture = project("files_tree_none");
        let large = fixture.root().join("large.bin");
        std::fs::File::create(&large)
            .and_then(|file| file.set_len(BYTES + 1))
            .unwrap();
        assert_eq!(tree(&fixture, &["large.bin".into()]).at_start(), None);
        let empty = Fixture::new("files_tree_unborn");
        empty.git_init();
        assert!(tree(&empty, &[]).at_start().is_some());
        let plain = Fixture::new("files_tree_plain");
        assert_eq!(tree(&plain, &[]).at_start(), None);
    }
}
