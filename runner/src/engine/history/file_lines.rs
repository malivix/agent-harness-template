//! The `FileLines` type.

/// The changed lines of a file as hashes. Equal hashes are only candidates, and their text is
/// compared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileLines {
    /// The lines that were added.
    pub added: Vec<u64>,
    /// The lines that were removed.
    pub removed: Vec<u64>,
}
