//! The `FileStamp` type.

use std::time::SystemTime;

/// What tells one state of a file from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    /// Its size in bytes.
    pub size: u64,
    /// False for a link or a device: nobody reads those.
    pub is_regular: bool,
    /// When its text was written.
    pub written: Option<SystemTime>,
    /// When anything of it changed. On Unix nobody can set it back. Elsewhere it is the time when
    /// the file was made.
    pub changed: Option<SystemTime>,
    /// The device and the number of the file on it. Without Unix nothing is known.
    pub inode: Option<(u64, u64)>,
}
