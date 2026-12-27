//! The `StoreFolder` type.

pub(super) mod disk;

use std::io;
use std::path::{Path, PathBuf};

use super::{Context, Kind};

/// The levels between the Git folder and the kinds.
const LEVELS: [&str; 3] = ["harness", "store", "v1"];

/// Where the store of a project is: `harness/store/v1` in the Git folder that all worktrees share.
/// No commit can bring files there, so each table was written on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreFolder {
    root: PathBuf,
    path: PathBuf,
}

impl StoreFolder {
    /// The store of the repository with this Git folder. It creates nothing.
    #[must_use]
    pub fn below(git_folder: &Path) -> Self {
        Self {
            root: git_folder.to_owned(),
            path: git_folder.join("harness/store/v1"),
        }
    }

    /// The folder of all kinds.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder of one kind. In it is one folder for each generation.
    #[must_use]
    pub fn kind(&self, kind: Kind) -> PathBuf {
        self.path.join(kind.folder())
    }

    /// The folder `inner` of the store, or `None` when it is not there. A link on the way is an
    /// error: it can lead to files that are not ours.
    pub(super) fn find(&self, inner: &[&str]) -> io::Result<Option<PathBuf>> {
        let mut at = self.root.clone();
        for level in LEVELS.iter().chain(inner) {
            at.push(level);
            if !disk::is_folder(&at)? {
                return Ok(None);
            }
        }
        Ok(Some(at))
    }

    /// As [`StoreFolder::find`], and makes what is missing. The Git folder itself is not made.
    pub(super) fn make(&self, inner: &[&str]) -> io::Result<PathBuf> {
        let mut at = self.root.clone();
        for level in LEVELS {
            at.push(level);
            disk::make_folder(&at)?;
        }
        for level in inner {
            at.push(level);
            disk::make_folder(&at)?;
        }
        Ok(at)
    }
}

/// The name of the folder of a context. The whole context stands in each table.
pub(super) fn context_folder(context: &Context) -> String {
    hex(&context.0[..8])
}

/// Lowercase hex digits.
pub(super) fn hex(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(u32::from(half), 16);
    let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    digits.filter_map(digit).collect()
}
