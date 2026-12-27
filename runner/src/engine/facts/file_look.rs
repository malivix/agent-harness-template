//! The `FileLook` type.

use super::FileStamp;

/// What the list saw when it looked at a file. A second look tells whether it is still the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileLook {
    /// Nobody looked: an old version, whose bytes cannot change, or a set that was made by hand.
    #[default]
    Unknown,
    /// No file: nothing at all, or a folder.
    Absent,
    /// The system did not tell.
    Refused,
    /// A file, a link or a device.
    There(FileStamp),
}

impl FileLook {
    /// True for a link or a device. What a link leads to stands in the list itself, or it is no part
    /// of the project, so the link has no code of its own.
    #[must_use]
    pub fn is_link(&self) -> bool {
        matches!(self, Self::There(stamp) if !stamp.is_regular)
    }
}
