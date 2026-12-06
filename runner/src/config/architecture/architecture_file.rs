//! The `Architecture` type of the `architecture` module, in its own file (CODE-13).

use crate::exit::HarnessError;
use std::path::{Path, PathBuf};

use super::{CrateRow, RawFile, check_file};

/// The parsed `harness/architecture.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Architecture {
    /// Every crate entry, sorted by name.
    pub crates: Vec<CrateRow>,
    /// The layers, lowest first.
    pub layers: Vec<String>,
}

impl Architecture {
    /// Reads and checks `harness/architecture.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing, has an unknown key, or
    /// gives a crate a layer that `layers` does not list.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = root.join("harness").join("architecture.toml");
        Self::parse(&crate::config::read(&path)?, &path)
    }

    /// Parses and checks the text of an architecture file.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] as [`Architecture::load`] does.
    pub fn from_toml(text: &str) -> Result<Self, HarnessError> {
        Self::parse(text, &PathBuf::from("harness/architecture.toml"))
    }

    fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let raw: RawFile = crate::config::parse_toml(text, path)?;
        check_file(text, raw).map_err(|(line, message)| HarnessError::Config {
            path: path.to_path_buf(),
            line,
            message,
        })
    }

    /// The names of the crates with `core = true`, for `{core_packages}`.
    #[must_use]
    pub fn core_crates(&self) -> Vec<&str> {
        self.crates
            .iter()
            .filter(|row| row.core)
            .map(|row| row.name.as_str())
            .collect()
    }
}
