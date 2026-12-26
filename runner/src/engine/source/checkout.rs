//! The `Checkout` type.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use super::super::ByteSource;
use super::super::answer::Reason;
use super::super::facts::{ByteOrigin, FileLook, ObjectId, SourceFile, SourceSet};
use super::disk;
use super::lines;
use super::objects::Objects;
use crate::engine::Limits;
use crate::exit::HarnessError;
use crate::git::partial;

/// Reads files from the checkout and old versions from Git. All old versions come from one Git
/// process.
///
/// An old version is fetched when it is read, so only those that a worker holds take memory.
/// Each file of the checkout must still be as the list saw it: all files that were read belong
/// to one moment.
#[derive(Debug)]
pub struct Checkout {
    root: PathBuf,
    /// `None` when `set` names no old version. Then no Git runs.
    old: Option<Mutex<Objects>>,
    is_partial: OnceLock<bool>,
}

impl Checkout {
    /// Starts the Git that gives the old versions that `set` names.
    ///
    /// # Errors
    ///
    /// When Git cannot be started. A version that Git does not have is an error of
    /// [`ByteSource::read`] for that file.
    pub fn open(set: &SourceSet) -> Result<Self, HarnessError> {
        let is_old = |file: &SourceFile| file.origin != ByteOrigin::Disk;
        let old = if set.files.iter().any(is_old) {
            Some(Mutex::new(Objects::open(&set.root)?))
        } else {
            None
        };
        Ok(Self {
            root: set.root.clone(),
            old,
            is_partial: OnceLock::new(),
        })
    }

    fn read_disk(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        let path = self.root.join(&file.path);
        let look = if file.look == FileLook::Unknown {
            disk::look(&path)
        } else {
            file.look
        };
        if file.hidden && look == FileLook::Absent && disk::look(&path) == FileLook::Absent {
            return Err(Reason::HiddenByGit);
        }
        disk::read(&path, look, into)
    }

    fn read_old(&self, id: ObjectId, size: u64, into: &mut Vec<u8>) -> Result<(), Reason> {
        if size > Limits::FILE_BYTES as u64 {
            return Err(Reason::TooLarge);
        }
        let old = self.old.as_ref().ok_or(Reason::Unreadable)?;
        // A reader that panicked left the pipe at a wrong place. The next answer then does not
        // fit its question, which is an error and no wrong text.
        let mut objects = old.lock().unwrap_or_else(PoisonError::into_inner);
        let found = objects
            .file(id, into)
            .map_err(|_error| Reason::Unreadable)?;
        drop(objects);
        match found {
            Some(object) if object.id != id => Err(Reason::Unreadable),
            Some(object) if object.size > Limits::FILE_BYTES as u64 => Err(Reason::TooLarge),
            Some(_) => Ok(()),
            None if self.is_partial() => Err(Reason::PartialClone),
            None => Err(Reason::Unreadable),
        }
    }

    /// Asked once, and only when a version is missing.
    fn is_partial(&self) -> bool {
        *self
            .is_partial
            .get_or_init(|| partial::is_partial(&self.root).unwrap_or(false))
    }
}

impl ByteSource for Checkout {
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason> {
        into.clear();
        let done = match file.origin {
            ByteOrigin::Disk => self.read_disk(file, into),
            ByteOrigin::Git(id) => self.read_old(id, file.size, into),
        };
        let done = done.and_then(|()| {
            if lines::is_pointer(into) {
                Err(Reason::NotText)
            } else {
                Ok(())
            }
        });
        if done.is_err() {
            into.clear();
        }
        done
    }
}
