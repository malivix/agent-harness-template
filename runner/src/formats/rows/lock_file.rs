//! The `LockFile` type.

use std::path::Path;
use std::sync::Arc;

use super::LockedPackage;

/// The exact packages of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockFile {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// The packages, in the order of the file.
    pub packages: Vec<LockedPackage>,
}
