//! The row of a commit.

use super::CodecFault;
use crate::engine::CommitFacts;
use crate::engine::facts::ObjectId;

/// The bytes of a commit, without its ID, which is the key.
///
/// # Errors
///
/// [`CodecFault::TooLong`] or [`CodecFault::NotBuilt`].
pub fn encode(_commit: &CommitFacts) -> Result<Vec<u8>, CodecFault> {
    Err(CodecFault::NotBuilt)
}

/// The commit `id` from its bytes.
///
/// # Errors
///
/// [`CodecFault::Damaged`] or [`CodecFault::NotBuilt`].
pub fn decode(_id: ObjectId, _row: &[u8]) -> Result<CommitFacts, CodecFault> {
    Err(CodecFault::NotBuilt)
}
