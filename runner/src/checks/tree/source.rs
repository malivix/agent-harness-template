//! The `Source` type of the `tree` module, in its own file (CODE-13).

use crate::exit::HarnessError;
use crate::syntax::Parsed;
use std::path::Path;

/// Where the reader takes files from.
pub trait Source {
    /// Reads and parses the file at `path`, relative to the root.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Environment`] when the file cannot be read.
    fn parse(&self, path: &Path) -> Result<Parsed, HarnessError>;

    /// True when `path`, relative to the root, is a file.
    fn is_file(&self, path: &Path) -> bool;
}
