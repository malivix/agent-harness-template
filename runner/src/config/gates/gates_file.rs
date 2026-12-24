//! The `GatesFile` type of the `gates` module, in its own file (CODE-13).

use crate::checks::{CHECKS, CheckEntry};
use crate::exit::HarnessError;
use std::path::{Path, PathBuf};

use super::{RawFile, Step, check_file};

/// The parsed `harness/gates.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatesFile {
    /// The default branch, from `[repo]`.
    pub default_branch: String,
    /// The steps of `verify fast`.
    pub fast: Vec<Step>,
    /// The steps of `verify full`.
    pub full: Vec<Step>,
    /// The steps of `verify scheduled`.
    pub scheduled: Vec<Step>,
}

impl GatesFile {
    /// Reads and checks `harness/gates.toml` under `root`, against [`CHECKS`].
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing or invalid, or a `report` is
    /// outside the project. Only this copy is checked for that: an older value at the merge base
    /// must not stop the branch that repairs it.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = root.join("harness").join("gates.toml");
        let file = Self::parse(&crate::config::read(&path)?, &path, Some(CHECKS))?;
        let steps = file.fast.iter().chain(&file.full).chain(&file.scheduled);
        for step in steps {
            if let Some(report) = &step.parse.report
                && !crate::own_paths::stays_below(report)
            {
                return Err(HarnessError::Config {
                    path,
                    line: None,
                    message: format!(
                        "step `{}`: `report` is `{report}`; use a relative path in the project",
                        step.id
                    ),
                });
            }
        }
        Ok(file)
    }

    /// Parses and checks the text of a gates file, against [`CHECKS`].
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for any rule of harness.md the text breaks.
    pub fn from_toml(text: &str) -> Result<Self, HarnessError> {
        Self::from_toml_with(text, CHECKS)
    }

    /// Parses and checks the text of a gates file. A `check` step must name an entry of
    /// `registry`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for any rule of harness.md the text breaks.
    pub fn from_toml_with(text: &str, registry: &[CheckEntry]) -> Result<Self, HarnessError> {
        Self::parse(text, &PathBuf::from("harness/gates.toml"), Some(registry))
    }

    /// Parses and checks the text of a gates file, as [`Self::from_toml_with`] does, except
    /// that a `check` step may name any check. The default branch's copy is read this way, so
    /// a branch that deletes a check and its step can still plan against it.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for any other rule of harness.md the text
    /// breaks.
    pub fn from_toml_any_check(text: &str) -> Result<Self, HarnessError> {
        Self::parse(text, &PathBuf::from("harness/gates.toml"), None)
    }

    /// The sum of the fast-tier `timeout_s` values, in seconds (ruling R-19).
    #[must_use]
    pub fn fast_budget(&self) -> u32 {
        budget(self.fast.iter())
    }

    fn parse(
        text: &str,
        path: &Path,
        registry: Option<&[CheckEntry]>,
    ) -> Result<Self, HarnessError> {
        let raw: RawFile = crate::config::parse_toml(text, path)?;
        check_file(text, raw, registry).map_err(|(line, message)| HarnessError::Config {
            path: path.to_path_buf(),
            line,
            message,
        })
    }
}

/// The sum of the `timeout_s` values of `steps`, in seconds.
pub fn budget<'a>(steps: impl Iterator<Item = &'a Step>) -> u32 {
    steps.filter_map(|step| step.timeout_s).sum()
}
