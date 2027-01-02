//! The `Place` type of the `message` module, in its own file (CODE-13).

use crate::walk::path_text;
use std::path::Path;

/// Where a problem is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The file, relative to the repository.
    pub path: String,
    /// The line, from 1.
    pub line: Option<u32>,
    /// The first and the last column of the part that is meant, from 1.
    pub columns: Option<(u32, u32)>,
}

impl Place {
    /// A place in `path`.
    #[must_use]
    pub fn new(path: &Path, line: Option<u32>) -> Self {
        Self {
            path: path_text(path),
            line,
            columns: None,
        }
    }

    /// `path:line:column`, as far as it is known.
    pub(crate) fn text(&self) -> String {
        let mut text = self.path.clone();
        if let Some(line) = self.line {
            text = format!("{text}:{line}");
            if let Some((column, _)) = self.columns {
                text = format!("{text}:{column}");
            }
        }
        super::plain(&text)
    }
}
