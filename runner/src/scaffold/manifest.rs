//! `harness-template.toml`: the owner class of each template file.

use std::path::Path;

use serde::Deserialize;

use super::lock::Class;
use crate::exit::HarnessError;

/// The manifest file name, at the root of the template source.
pub const FILE: &str = "harness-template.toml";

/// The parsed manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The manifest version, 1.
    pub version: u32,
    /// Globs of the files the project owns after init.
    #[serde(default)]
    pub local: Vec<String>,
    /// Globs of the files whose lines merge into the project's copy.
    #[serde(default)]
    pub merged: Vec<String>,
}

impl Manifest {
    /// Reads the manifest of the source at `dir`; a missing file gives an empty manifest.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::Config`] for an invalid file.
    pub fn load(dir: &Path) -> Result<Self, HarnessError> {
        let path = dir.join(FILE);
        if !path.is_file() {
            return Ok(Self {
                version: 1,
                ..Self::default()
            });
        }
        crate::config::parse_toml(&crate::config::read(&path)?, &path)
    }

    /// The class of the template file at `path`.
    #[must_use]
    pub fn class_of(&self, path: &str) -> Class {
        let hit = |globs: &[String]| {
            globs
                .iter()
                .any(|glob| glob == path || crate::walk::glob_matches(glob, path))
        };
        if hit(&self.local) {
            Class::Local
        } else if hit(&self.merged) {
            Class::Merged
        } else {
            Class::Template
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_manifest_sorts_the_template_files() {
        let manifest = Manifest::load(&super::super::source::built_in()).unwrap();
        assert_eq!(manifest.class_of("README.md"), Class::Local);
        assert_eq!(manifest.class_of("docs/product/vision.md"), Class::Local);
        assert_eq!(manifest.class_of("SECURITY.md"), Class::Local);
        assert_eq!(manifest.class_of("docs/improve.md"), Class::Template);
        assert_eq!(manifest.class_of(".gitignore"), Class::Merged);
        assert_eq!(
            manifest.class_of("docs/standards/agent-conduct.md"),
            Class::Template
        );
    }
}
