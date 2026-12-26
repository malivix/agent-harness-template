//! The `CopyMark` type.

/// The hash of a window of tokens. The seed is random for each process. A hit is only a
/// candidate, and its text is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CopyMark {
    /// The hash.
    pub hash: u64,
    /// The first token of the window.
    pub token: u32,
    /// The line of that token.
    pub line: u32,
}
