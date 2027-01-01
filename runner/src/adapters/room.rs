//! The `Room` type.

use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::exit::HarnessError;
use crate::git;

/// A throwaway folder. Dropping it removes all that is in it.
///
/// It stops no program: a step cleans up after its own one, and what an adapter starts beside it,
/// the adapter stops.
///
/// A run that was killed leaves its room behind. So each room has a file beside it that its run keeps
/// locked, and the system opens that lock when the run ends in any way.
#[derive(Debug)]
pub struct Room {
    folder: PathBuf,
    label: String,
    /// `None` on a disk without locks.
    lock: Option<File>,
}

/// No run takes that long. A lock may not be seen from inside of a container, but the time is.
const LONGEST: Duration = Duration::from_hours(24);

/// The ending of the file beside a room.
const LOCK: &str = "lock";

impl Room {
    /// Makes a room below `parent`. Its label is random.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn open(parent: &Path) -> Result<Self, HarnessError> {
        let label = format!("harness-{}", random_name());
        let make = || {
            std::fs::create_dir_all(parent)?;
            // The path stands in the environment of programs that run in other folders.
            let folder = parent.canonicalize()?.join(&label);
            // First the lock, so that no room is ever seen without its own.
            let file = folder.with_extension(LOCK);
            let lock = File::create_new(&file)?;
            let lock = lock.try_lock().is_ok().then_some(lock);
            if lock.is_none() {
                std::fs::remove_file(&file)?;
            }
            git::reserve_directory(&folder)?;
            Ok((folder, lock))
        };
        let (folder, lock) = make().map_err(|error: std::io::Error| {
            fault(format!(
                "cannot make a room in {}: {error}",
                parent.display()
            ))
        })?;
        Ok(Self {
            folder,
            label,
            lock,
        })
    }

    /// Removes the rooms below `parent` that killed runs left: those whose lock is open and older than
    /// any run. What cannot be read or removed stays for the next time.
    pub(crate) fn sweep(parent: &Path) {
        let entries = std::fs::read_dir(parent).into_iter().flatten().flatten();
        for file in entries.map(|entry| entry.path()) {
            let is_ours = file.file_stem().is_some_and(is_label)
                && file.extension().is_some_and(|ending| ending == LOCK);
            // A link could lead to a file of somebody else.
            if !is_ours || !file.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
                continue;
            }
            let Ok(lock) = File::open(&file) else {
                continue;
            };
            let age = lock.metadata().and_then(|meta| meta.modified());
            let age = age.ok().and_then(|made| made.elapsed().ok());
            if age.is_some_and(|age| age > LONGEST) && lock.try_lock().is_ok() {
                remove(&file.with_extension(""));
            }
        }
    }

    /// Its folder.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The label for everything that is started outside of the process tree, such as a container.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Makes a repository in `folder` with one commit that holds the files there, and gives the
    /// commit.
    ///
    /// # Errors
    ///
    /// When Git cannot do it.
    pub(crate) fn repository(&self, folder: &Path) -> Result<String, HarnessError> {
        let run = |words: &[&str]| {
            self.git(|git| {
                git.arg("-C").arg(folder).args(words);
                for role in ["AUTHOR", "COMMITTER"] {
                    git.env(format!("GIT_{role}_NAME"), "case")
                        .env(format!("GIT_{role}_EMAIL"), "case@example.invalid");
                }
                git
            })
        };
        run(&["init", "--quiet", "--template="])?;
        run(&["add", "-A"])?;
        let tree = run(&["write-tree"])?;
        run(&["commit-tree", "-m", "the base", &tree])
    }

    fn git(&self, fill: impl FnOnce(&mut Command) -> &mut Command) -> Result<String, HarnessError> {
        #[cfg(not(test))]
        let mut command = Command::new("git");
        #[cfg(test)]
        let mut command = crate::fixture::git_command();
        #[cfg(test)]
        crate::fixture::isolate(&mut command, &self.folder);
        for name in [
            "GIT_DIR",
            "GIT_COMMON_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
        ] {
            command.env_remove(name);
        }
        fill(&mut command)
            .current_dir(&self.folder)
            .stdin(Stdio::null());
        let output =
            crate::launch::output(&mut command).map_err(|error| git::start_error(&error))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        }
        let text = String::from_utf8_lossy(&output.stderr);
        Err(fault(format!("Git made no checkout: {}", text.trim())))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        remove(&self.folder);
        // Not before, so that no other run removes it at the same time.
        drop(self.lock.take());
    }
}

/// Removes a room and then the file beside it, which stays with a room that cannot go.
fn remove(folder: &Path) {
    let is_gone = || match std::fs::remove_dir_all(folder) {
        Ok(()) => true,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    };
    if !is_gone() {
        open_folders(folder);
        if !is_gone() {
            return;
        }
    }
    let _removed = std::fs::remove_file(folder.with_extension(LOCK));
}

fn is_label(name: &std::ffi::OsStr) -> bool {
    let random = name.to_str().and_then(|name| name.strip_prefix("harness-"));
    random.is_some_and(|own| own.len() == 32 && own.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Gives back the right to empty the folders below `top`, which a program can have taken away.
fn open_folders(top: &Path) {
    let mut folders = vec![top.to_path_buf()];
    while let Some(folder) = folders.pop() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let all = std::fs::Permissions::from_mode(0o700);
            let _changed = std::fs::set_permissions(&folder, all);
        }
        let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        // `file_type` does not follow links.
        let inner = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
        folders.extend(inner.map(|entry| entry.path()));
    }
}

/// A name that nobody can guess: the hasher takes its keys from the system.
pub(super) fn random_name() -> String {
    let half = |salt: u8| RandomState::new().hash_one(salt);
    format!("{:016x}{:016x}", half(0), half(1))
}

fn fault(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "check the log of the step, then run it again".to_owned(),
    }
}

#[cfg(all(test, unix))]
mod tests;
