//! The `Access` type.

/// What is done with a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Access {
    /// It is read.
    Read,
    /// It is written.
    Write,
    /// It is read and then written, such as `x.count += 1`.
    ReadWrite,
}
