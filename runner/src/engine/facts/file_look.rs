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
