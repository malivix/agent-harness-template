//! The `ContractField` type.

/// A field of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractField {
    /// Its name.
    pub name: String,
    /// Its type, as written.
    pub written: String,
    /// It must be there.
    pub is_needed: bool,
    /// Its number in Protocol Buffers.
    pub number: Option<u32>,
    /// Its line.
    pub line: u32,
}
