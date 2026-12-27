//! The `ByteOrigin` type.

use super::ObjectId;

/// Where the bytes of a version of a file are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ByteOrigin {
    /// In the checkout.
    Disk,
    /// In Git, as this blob.
    Git(ObjectId),
}
