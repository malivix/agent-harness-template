//! The `MilestonesFile` type of the `milestones` module, in its own file (CODE-13).

use std::path::Path;

use super::{Milestone, RawFile, check_rows, file_path};
use crate::exit::HarnessError;

/// The parsed `harness/milestones.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MilestonesFile {
    /// Every milestone, in file order.
    pub milestones: Vec<Milestone>,
}

impl MilestonesFile {
    /// Reads and checks `harness/milestones.toml` under `root`.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] when the file is missing, has an unknown key, repeats
    /// a milestone or an acceptance ID, or holds an ID of the wrong form.
    pub fn load(root: &Path) -> Result<Self, HarnessError> {
        let path = file_path(root);
        Self::parse(&crate::config::read(&path)?, &path)
    }

    /// Parses and checks the text of a milestones file. `path` is the path an error names.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] as [`MilestonesFile::load`] does.
    pub fn parse(text: &str, path: &Path) -> Result<Self, HarnessError> {
        let raw: RawFile = crate::config::parse_toml(text, path)?;
        let milestones = check_rows(text, raw).map_err(|(line, message)| HarnessError::Config {
            path: path.to_path_buf(),
            line,
            message,
        })?;
        Ok(Self { milestones })
    }

    /// The milestones from the first one up to and including `id`, or `None` when no
    /// milestone has that ID.
    #[must_use]
    pub fn up_to(&self, id: &str) -> Option<&[Milestone]> {
        let end = self
            .milestones
            .iter()
            .position(|milestone| milestone.id == id)?;
        self.milestones.get(..=end)
    }
}
