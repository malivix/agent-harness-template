//! The `Broken` type of the `syntax` module, in its own file (CODE-13).

/// A file that `syn` could not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    /// The 1-based line of the error, when `syn` reports one.
    pub line: Option<u32>,
    /// What `syn` says is wrong.
    pub message: String,
}
