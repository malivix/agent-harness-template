//! The `ProjectSettings` type.

use std::path::PathBuf;

use super::answer::{Gap, Reason};
use super::{ImportAlias, SourcePackage};

/// What an import needs to know from manifests, in one form for all languages. The formats fill
/// it for each side, so a changed manifest also changes the links of unchanged files.
///
/// The default is no project without manifests: it is [`Reason::NotBuilt`], so a caller that
/// forgets them makes no import certain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSettings {
    /// Crates, modules and packages of the project, sorted by folder.
    pub packages: Vec<SourcePackage>,
    /// Other names for folders, from `paths` in `tsconfig.json`. As in TypeScript an exact name
    /// counts first and then the pattern with the longest text before its `*`, whatever the order.
    pub aliases: Vec<ImportAlias>,
    /// Folders from which Python looks for modules.
    pub source_folders: Vec<PathBuf>,
    /// Manifests that were not read. Then an import that fits nothing is not known, and it is
    /// not taken for a package.
    pub gaps: Vec<Gap>,
}

impl ProjectSettings {
    /// Nothing is known, because of `reason`.
    #[must_use]
    pub fn unknown(reason: Reason) -> Self {
        Self {
            packages: Vec::new(),
            aliases: Vec::new(),
            source_folders: Vec::new(),
            gaps: vec![Gap::whole(reason)],
        }
    }
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self::unknown(Reason::NotBuilt)
    }
}
