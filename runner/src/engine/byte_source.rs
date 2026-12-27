//! The `ByteSource` trait.

use std::fmt;

use super::answer::Reason;
use super::facts::SourceFile;

/// Gives the bytes of a file, from the checkout or from Git. Workers share it.
///
/// Tests of the engine use a map in memory.
pub trait ByteSource: Sync + fmt::Debug {
    /// Puts the bytes of `file` into `into`, which is emptied first.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] above 8 MiB, without reading more than that,
    /// [`Reason::ChangedMeanwhile`] when size or time changed while it was read,
    /// [`Reason::Unreadable`] for a link, a device or a refusal, and
    /// [`Reason::HiddenByGit`] for a file that a sparse checkout left out.
    fn read(&self, file: &SourceFile, into: &mut Vec<u8>) -> Result<(), Reason>;
}
