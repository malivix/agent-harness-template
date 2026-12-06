//! The `QualityFile` type of the `quality` module, in its own file (CODE-13).

use crate::exit::HarnessError;
use std::path::{Path, PathBuf};

use super::{QualityRow, RawFile, Stage, check_rows};

/// The parsed `harness/quality.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QualityFile {
    /// Every row, in file order.
    pub rows: Vec<QualityRow>,
}

impl QualityFile {
    /// Reads and checks `harness/quality.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing, has an unknown key or
    /// stage, or repeats a row.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = root.join("harness").join("quality.toml");
        Self::parse(&crate::config::read(&path)?, &path)
    }

    /// Parses and checks the text of a quality file.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] as [`QualityFile::load`] does.
    pub fn from_toml(text: &str) -> Result<Self, HarnessError> {
        Self::parse(text, &PathBuf::from("harness/quality.toml"))
    }

    /// Parses the text of a quality file that `path` names in errors, such as
    /// `main:harness/quality.toml` for a default-branch copy.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] as [`QualityFile::load`] does.
    pub fn from_toml_at(text: &str, path: &Path) -> Result<Self, HarnessError> {
        Self::parse(text, path)
    }

    /// The rows a run judges by, from the default-branch copy `default` and the branch copy
    /// `branch`, keyed by measure and step. A row gates when either copy gates it. Otherwise
    /// the default-branch stage holds, so a branch cannot demote a row. A row only the branch
    /// holds keeps its branch stage, and a row only the default holds stays.
    #[must_use]
    pub fn stricter(default: &Self, branch: &Self) -> Self {
        let same =
            |left: &QualityRow, right: &QualityRow| left.qm == right.qm && left.step == right.step;
        let mut rows: Vec<QualityRow> = default
            .rows
            .iter()
            .map(|row| {
                let mut kept = row.clone();
                let gated = branch
                    .rows
                    .iter()
                    .any(|new| same(new, row) && new.stage == Stage::Gate);
                if gated {
                    kept.stage = Stage::Gate;
                }
                kept
            })
            .collect();
        for row in &branch.rows {
            if !default.rows.iter().any(|old| same(old, row)) {
                rows.push(row.clone());
            }
        }
        Self { rows }
    }

    fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let raw: RawFile = crate::config::parse_toml(text, path)?;
        let rows = check_rows(text, raw).map_err(|(line, message)| HarnessError::Config {
            path: path.to_path_buf(),
            line,
            message,
        })?;
        Ok(Self { rows })
    }
}
