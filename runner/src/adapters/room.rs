//! The `Room` type.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::exit::HarnessError;

/// A throwaway folder with everything that was started in it. Dropping it stops and removes all.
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
    pub fn open(_parent: &Path) -> Result<Self, HarnessError> {
        Err(HarnessError::not_built("the room of an adapter"))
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

    /// Starts a program that lives until the room is dropped, such as a server.
    ///
    /// # Errors
    ///
    /// When it cannot be started.
    pub fn start(&self, _command: Command) -> Result<(), HarnessError> {
        Err(self.not_built())
    }

    /// Checks out `commit` in a folder of the room.
    ///
    /// # Errors
    ///
    /// When Git cannot do it.
    pub fn worktree(&self, _root: &Path, _commit: &str) -> Result<PathBuf, HarnessError> {
        Err(self.not_built())
    }

    fn not_built(&self) -> HarnessError {
        HarnessError::not_built(&format!("the room {}", self.folder.display()))
    }
}
