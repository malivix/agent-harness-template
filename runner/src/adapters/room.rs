//! The `Room` type.

use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::exit::HarnessError;
use crate::git;

/// A throwaway folder. Dropping it removes all that is in it.
///
/// It stops no program: a step cleans up after its own one, and what an adapter starts beside it,
/// the adapter stops.
#[derive(Debug)]
pub struct Room {
    folder: PathBuf,
    label: String,
}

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
            git::reserve_directory(&folder)?;
            Ok(folder)
        };
        let folder = make().map_err(|error: std::io::Error| {
            fault(format!(
                "cannot make a room in {}: {error}",
                parent.display()
            ))
        })?;
        Ok(Self { folder, label })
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
        let output = command.output().map_err(|error| git::start_error(&error))?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
        }
        let text = String::from_utf8_lossy(&output.stderr);
        Err(fault(format!("Git made no checkout: {}", text.trim())))
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if std::fs::remove_dir_all(&self.folder).is_err() {
            open_folders(&self.folder);
            let _removed = std::fs::remove_dir_all(&self.folder);
        }
    }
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
