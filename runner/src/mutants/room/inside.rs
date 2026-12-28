//! The `Inside` type: writes below one folder, and never through a link.
//!
//! This part of the runner works outside of the sandbox, and a program in the sandbox can have put a
//! link in place of any file or folder that it may write. So no part of a path below the folder is
//! trusted: what is no real folder on the way goes, and each file is made anew, so a second name of a
//! file elsewhere is not written either.

use std::fs::{File, OpenOptions, Permissions};
use std::io::{Error, ErrorKind, Result, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

/// The mode of a file that has no other one.
pub(super) const PLAIN: u32 = 0o644;

/// The flag `O_NOFOLLOW_ANY`: the system refuses a link in any part of the path, also one that a
/// program puts there right now.
#[cfg(target_os = "macos")]
const NO_LINK: i32 = 0x2000_0000;

/// A folder that no program in the sandbox can replace. Its path has no link.
#[derive(Clone, Copy, Debug)]
pub(super) struct Inside<'a>(pub(super) &'a Path);

impl Inside<'_> {
    /// The parts of `path` below the folder.
    fn parts<'p>(&self, path: &'p Path) -> Result<Vec<&'p std::ffi::OsStr>> {
        let outside = || Error::new(ErrorKind::InvalidInput, "a path outside of the room");
        let below = path.strip_prefix(self.0).map_err(|_error| outside())?;
        let parts = below.components().map(|part| match part {
            Component::Normal(name) => Ok(name),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => Err(outside()),
        });
        parts.collect()
    }

    /// Makes `path` a folder that is no link, with all folders above it.
    pub(super) fn folder(&self, path: &Path) -> Result<()> {
        let mut at = PathBuf::from(self.0);
        for part in self.parts(path)? {
            at.push(part);
            if at.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
                continue;
            }
            remove(&at)?;
            std::fs::create_dir(&at)?;
        }
        Ok(())
    }

    /// Removes `path`, whatever it is. A link goes, and what it names stays.
    pub(super) fn remove(&self, path: &Path) -> Result<()> {
        let parts = self.parts(path)?;
        let mut at = PathBuf::from(self.0);
        for part in parts.iter().take(parts.len().saturating_sub(1)) {
            at.push(part);
            // Behind a link stands nothing of the room.
            if !at.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
                return Ok(());
            }
        }
        remove(path)
    }

    /// A new and empty file at `path`, in place of what was there.
    pub(super) fn file(&self, path: &Path, mode: u32) -> Result<File> {
        self.folder(path.parent().unwrap_or(path))?;
        remove(path)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).mode(mode);
        #[cfg(target_os = "macos")]
        options.custom_flags(NO_LINK);
        let file = options.open(path)?;
        // The mask of the user took bits away.
        file.set_permissions(Permissions::from_mode(mode))?;
        Ok(file)
    }

    /// Writes `bytes` into a new file at `path`.
    pub(super) fn put(&self, path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
        self.file(path, mode)?.write_all(bytes)
    }
}

/// Removes `path` when it is there. It follows no link.
fn remove(path: &Path) -> Result<()> {
    let meta = match path.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        meta => meta?,
    };
    if !meta.is_dir() {
        return std::fs::remove_file(path);
    }
    match std::fs::remove_dir_all(path) {
        // A program can lock a folder for itself.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            open_up(path)?;
            std::fs::remove_dir_all(path)
        }
        done => done,
    }
}

/// Lets the user read and empty `folder` and all folders in it.
fn open_up(folder: &Path) -> Result<()> {
    std::fs::set_permissions(folder, Permissions::from_mode(0o700))?;
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            open_up(&entry.path())?;
        }
    }
    Ok(())
}
