//! The real path of a folder, in the form cargo and git print.

use std::path::{Component, Path, PathBuf, Prefix};

/// The real path of `path`: symlinks and `..` resolved, in the form cargo and git print. On
/// Windows `canonicalize` returns a verbatim path such as `\\?\D:\a`, while `cargo metadata`
/// prints `D:\a`, so a verbatim disk prefix becomes a plain one. A path that cannot be
/// resolved comes back as is.
#[must_use]
pub fn canonical(path: &Path) -> PathBuf {
    path.canonicalize()
        .map_or_else(|_| path.to_path_buf(), |real| plain(&real))
}

/// `path` with a verbatim disk prefix, `\\?\D:`, written as the plain `D:`. Any other path
/// comes back as is.
fn plain(path: &Path) -> PathBuf {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path.to_path_buf();
    };
    let Prefix::VerbatimDisk(letter) = prefix.kind() else {
        return path.to_path_buf();
    };
    let mut out = PathBuf::from(format!("{}:", char::from(letter)));
    out.extend(components);
    out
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

    /// cargo metadata prints `D:\a\x`, so the real path must not be the verbatim `\\?\D:\a\x`.
    #[cfg(windows)]
    #[test]
    fn verbatim_disk_becomes_plain() {
        assert_eq!(
            plain(Path::new(r"\\?\D:\a\nexo")),
            PathBuf::from(r"D:\a\nexo")
        );
        let here = canonical(Path::new(env!("CARGO_MANIFEST_DIR")));
        assert!(
            !here.to_string_lossy().starts_with(r"\\?\"),
            "{}",
            here.display()
        );
    }

    #[test]
    fn plain_keeps_other_paths() {
        assert_eq!(plain(Path::new("/a/b")), PathBuf::from("/a/b"));
    }
}
