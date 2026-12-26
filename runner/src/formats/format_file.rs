//! The `FormatFile` type.

use std::path::Path;
use std::sync::Arc;

/// A file for one of the readers.
#[derive(Clone, Copy, Debug)]
pub struct FormatFile<'a> {
    /// Its path below the root.
    pub path: &'a Arc<Path>,
    /// Its text.
    pub text: &'a str,
}
