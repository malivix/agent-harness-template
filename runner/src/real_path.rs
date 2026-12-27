//! The real path of a folder, in the form cargo and git print.

use std::path::{Path, PathBuf};

/// The real path of `path`: symlinks and `..` resolved, in the form cargo and git print. A
/// path that cannot be resolved comes back as is.
#[must_use]
pub fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_resolves_parent_parts() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let roundabout = here.join("..").join("runner");
        assert_eq!(canonical(&roundabout), canonical(here));
        assert!(!canonical(&roundabout).ends_with(".."));
    }

    #[test]
    fn canonical_keeps_a_missing_path() {
        let missing = Path::new("/no/such/folder/for/xtask");
        assert_eq!(canonical(missing), missing);
    }
}
