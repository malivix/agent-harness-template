//! The `DocumentLink` type.

/// A link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentLink {
    /// Where it leads, as written.
    pub target: String,
    /// Its line.
    pub line: u32,
}
