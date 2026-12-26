//! The `StoreFolder` type.

pub(super) mod disk;

use std::io;
use std::path::{Path, PathBuf};

use super::{Context, Kind};

/// The levels between the main checkout and the kinds.
const LEVELS: [&str; 3] = [".harness", "store", "v1"];

/// Where the store of a project is: `.harness/store/v1` in the main checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreFolder {
    root: PathBuf,
    path: PathBuf,
}

impl StoreFolder {
    /// The store of this main checkout. It creates nothing.
    #[must_use]
    pub fn below(main_checkout: &Path) -> Self {
        Self {
            root: main_checkout.to_owned(),
            path: main_checkout.join(".harness/store/v1"),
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

    /// As [`StoreFolder::find`], and makes what is missing. The main checkout itself is not made.
    pub(super) fn make(&self, inner: &[&str]) -> io::Result<PathBuf> {
        let mut at = self.root.clone();
        for level in LEVELS {
            at.push(level);
            disk::make_folder(&at)?;
        }
        self.hide_from_git()?;
        for level in inner {
            at.push(level);
            disk::make_folder(&at)?;
        }
        Ok(at)
    }

    /// Git must not see the tables, also in a project that does not ignore `.harness`.
    fn hide_from_git(&self) -> io::Result<()> {
        let ignore = self.path.with_file_name(".gitignore");
        match disk::state(&ignore) {
            // An empty one is what a power failure leaves.
            Ok(state) if state.is_none_or(|(size, _)| size > 0) => Ok(()),
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            Ok(_) | Err(_) => disk::put(&ignore, b"*\n", &self.path),
        }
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
