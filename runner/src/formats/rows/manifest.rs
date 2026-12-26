//! The `Manifest` type.

use std::path::Path;
use std::sync::Arc;

use super::{Dependency, ManifestKind};

/// What a package says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its form.
    pub kind: ManifestKind,
    /// The name of the package.
    pub name: Option<String>,
    /// Its version.
    pub version: Option<String>,
    /// Its licence, as written.
    pub licence: Option<String>,
    /// What it needs, in the order of the file.
    pub dependencies: Vec<Dependency>,
    /// The files where it starts, as written: `[lib] path`, `main`, `exports`.
    pub entries: Vec<String>,
    /// Folders from which Python looks for modules, as written.
    pub source_folders: Vec<String>,
}
