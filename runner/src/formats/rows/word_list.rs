//! The `WordList` type.

use std::path::Path;
use std::sync::Arc;

/// A list of words that a project keeps, such as allowed terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordList {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// The words, sorted.
    pub words: Vec<String>,
}
