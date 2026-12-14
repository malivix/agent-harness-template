//! The `Tool` type of the `tools` module, in its own file (CODE-13).

use std::path::Path;

use super::{Install, Installed};
use crate::exit::HarnessError;

/// One pinned outside tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// The name of the row, which is also the name of the installed program.
    pub key: String,
    /// The exact version, such as `0.9.152`.
    pub version: String,
    /// The repository URL of the tool.
    pub source: String,
    /// The SHA-256 of a binary install.
    pub sha256: Option<String>,
    /// True when the tool runs in CI only.
    pub ci_only: bool,
    /// How the tool is installed.
    pub install: Install,
    /// The arguments that make the program print its version.
    pub version_args: Vec<String>,
}

impl Tool {
    /// Only a direct binary install pins the installed bytes. A Cargo digest
    /// selects an optional release. A source build can differ from it.
    pub(crate) fn binary_digest(&self) -> Option<&str> {
        matches!(self.install, Install::Binary { .. })
            .then(|| self.sha256.as_deref().unwrap_or_default())
    }

    pub(crate) fn accepts_digest(&self, actual: &str) -> bool {
        self.binary_digest()
            .is_none_or(|pin| pin.eq_ignore_ascii_case(actual))
    }

    /// Bind the version to the same pinned bytes before and after the command.
    pub(crate) fn checked_probe(
        &self,
        path: &Path,
        hash: impl Fn(&Path) -> Result<String, HarnessError>,
        probe: impl FnOnce() -> Result<Installed, HarnessError>,
        recovery: impl Fn() -> String,
    ) -> Result<Installed, HarnessError> {
        if self.binary_digest().is_none() {
            return probe();
        }
        if !path.exists() {
            return Ok(Installed::Absent);
        }
        self.check_binary(path, &hash, &recovery)?;
        let result = probe()?;
        self.check_binary(path, hash, recovery)?;
        Ok(result)
    }

    pub(crate) fn check_binary(
        &self,
        path: &Path,
        hash: impl FnOnce(&Path) -> Result<String, HarnessError>,
        recovery: impl FnOnce() -> String,
    ) -> Result<(), HarnessError> {
        if self.binary_digest().is_some() && (!path.is_file() || !self.accepts_digest(&hash(path)?))
        {
            return Err(HarnessError::Environment {
                what: format!(
                    "binary `{}` does not match the SHA-256 in `harness/tools.toml`",
                    path.display()
                ),
                install: recovery(),
            });
        }
        Ok(())
    }
}
