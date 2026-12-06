//! A planted fault for the DES-11 `LinkedList` row.

/// Holds a list.
#[derive(Debug, Default)]
pub struct Chain {
    /// The links.
    pub links: std::collections::LinkedList<u8>,
}
