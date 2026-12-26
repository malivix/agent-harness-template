//! The `CodecFault` type.

/// Why a row could not be written or read. The row then counts as not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodecFault {
    /// The bytes end too early, go on too long or have a value that cannot be.
    Damaged,
    /// A text or a list does not fit its length field.
    TooLong,
    /// This part is not built.
    NotBuilt,
}
