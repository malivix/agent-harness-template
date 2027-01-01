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
    let remove = if meta.is_dir() {
        std::fs::remove_dir_all
    } else {
        std::fs::remove_file
    };
    match remove(path) {
        // A program can lock a folder for itself, and on macOS mark a file as fixed.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            unmark(path);
            if meta.is_dir() {
                open_up(path)?;
                // In a folder that was locked nobody saw the marks.
                unmark(path);
            }
            remove(path)
        }
        done => done,
    }
}

/// Takes the marks away that keep `path` and all in it from being deleted. It follows no link.
fn unmark(path: &Path) {
    if cfg!(target_os = "macos") {
        let mut find = std::process::Command::new("/usr/bin/find");
        find.arg("-P").arg(path);
        find.args([
            "-exec",
            "/usr/bin/chflags",
            "-h",
            "nouchg,nouappnd",
            "{}",
            "+",
        ]);
        // What still stands in the way says so when it is removed.
        let _said = crate::launch::status(find.stderr(std::process::Stdio::null()));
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

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// A program can mark a file so that nobody deletes it, not even its owner.
    #[test]
    fn a_file_that_is_marked_as_fixed_goes_too() {
        let fixture = Fixture::new("mutants_inside_fixed");
        for path in [
            "room/run/deep/a",
            "room/run/deep/own/b",
            "room/one",
            "other/kept",
        ] {
            fixture.write(path, "x");
        }
        let root = fixture.root().canonicalize().unwrap();
        let mark = |flag: &str, path: &str| {
            let mut chflags = std::process::Command::new("/usr/bin/chflags");
            let done = chflags.arg(flag).arg(root.join(path)).status();
            assert!(done.unwrap().success());
        };
        let link = root.join("room/run/deep/link");
        std::os::unix::fs::symlink(root.join("other/kept"), link).unwrap();
        let fixed = [
            "other/kept",
            "room/one",
            "room/run/deep/own/b",
            "room/run/deep/own",
            "room/run/deep",
        ];
        for path in fixed {
            mark("uchg", path);
        }
        let room = root.join("room");
        let inside = Inside(&room);
        let done = [room.join("run"), room.join("one")].map(|path| inside.remove(&path).is_ok());
        let is_other_fixed = std::fs::write(root.join("other/kept"), "y").is_err();
        for path in fixed {
            if root.join(path).exists() {
                mark("nouchg", path);
            }
        }
        assert_eq!(done, [true, true]);
        assert!(is_other_fixed, "what a link names stays as it is");
    }
}
