//! The `StoreFolder` type.

use std::path::{Path, PathBuf};

use super::Kind;

/// Where the store of a project is: `.harness/store/v1` in the main checkout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreFolder {
    path: PathBuf,
}

impl StoreFolder {
    /// The store of this main checkout. It creates nothing.
    #[must_use]
    pub fn below(main_checkout: &Path) -> Self {
        Self {
            path: main_checkout.join(".harness/store/v1"),
        }
    }

    /// The folder of all kinds.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The folder of one kind. In it is one folder for each generation.
    #[must_use]
    pub fn kind(&self, kind: Kind) -> PathBuf {
        self.path.join(kind.folder())
    }
}
