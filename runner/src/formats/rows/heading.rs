//! The `Heading` type.

/// A heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 1 for the highest.
    pub level: u8,
    /// Its text.
    pub text: String,
    /// Its line.
    pub line: u32,
}
