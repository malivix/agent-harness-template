//! The `ToolsFile` type of the `tools` module, in its own file (CODE-13).

use crate::exit::HarnessError;
use std::path::Path;

use super::{RawFile, Tool, check_row, file_path};

/// The rows of `harness/tools.toml`.
#[derive(Debug)]
pub struct ToolsFile {
    tools: Vec<Tool>,
}

impl ToolsFile {
    /// Reads and checks `harness/tools.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing, has a key that is not
    /// known, has a version range, or has a binary row without a `sha256`.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = file_path(root);
        Self::parse(&crate::config::read(&path)?, &path)
    }

    pub(super) fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let config = |line, message: String| HarnessError::Config {
            path: path.to_path_buf(),
            line,
            message,
        };
        let raw: RawFile = crate::config::parse_toml(text, path)?;
        let mut tools = Vec::new();
        for (key, row) in raw.tool {
            tools
                .push(check_row(text, &key, row).map_err(|(line, message)| config(line, message))?);
        }
        Ok(Self { tools })
    }

    /// Every row, sorted by key.
    #[must_use]
    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    /// The row named `key`.
    #[must_use]
    pub fn tool(&self, key: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.key == key)
    }
}
