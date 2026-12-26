//! The row of a name in a list from outside.

use super::CodecFault;

/// The bytes of the values of one name.
///
/// # Errors
///
/// [`CodecFault::TooLong`] or [`CodecFault::NotBuilt`].
pub fn encode(_values: &[String]) -> Result<Vec<u8>, CodecFault> {
    Err(CodecFault::NotBuilt)
}

/// The values from their bytes.
///
/// # Errors
///
/// [`CodecFault::Damaged`] or [`CodecFault::NotBuilt`].
pub fn decode(_row: &[u8]) -> Result<Vec<String>, CodecFault> {
    Err(CodecFault::NotBuilt)
}
