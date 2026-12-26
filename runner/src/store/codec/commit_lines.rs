//! The row of the changed lines of a commit.

use super::CodecFault;
use crate::engine::CommitLines;
use crate::engine::facts::ObjectId;

/// The bytes of the lines, without the ID of the commit, which is the key.
///
/// # Errors
///
/// [`CodecFault::TooLong`] or [`CodecFault::NotBuilt`].
pub fn encode(_lines: &CommitLines) -> Result<Vec<u8>, CodecFault> {
    Err(CodecFault::NotBuilt)
}

/// The lines of the commit `id` from their bytes.
///
/// # Errors
///
/// [`CodecFault::Damaged`] or [`CodecFault::NotBuilt`].
pub fn decode(_id: ObjectId, _row: &[u8]) -> Result<CommitLines, CodecFault> {
    Err(CodecFault::NotBuilt)
}
