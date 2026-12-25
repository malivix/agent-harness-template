//! The Git program of the tests.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Git by its full path. For a bare name and an environment with another `PATH`, the standard
/// library copies the test process at each start in place of a direct start.
pub(crate) fn program() -> &'static Path {
    static FOUND: OnceLock<PathBuf> = OnceLock::new();
    FOUND.get_or_init(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .map(|folder| folder.join("git"))
            .find(|file| file.is_file())
            .unwrap_or_else(|| PathBuf::from("git"))
    })
}

/// The commit that `HEAD` of the checkout at `root` names, without a start of Git. `None` in a
/// linked worktree, before the first commit and for a packed branch: ask Git there.
pub(crate) fn head(root: &Path) -> Option<String> {
    let folder = root.join(".git");
    let head = std::fs::read_to_string(folder.join("HEAD")).ok()?;
    let id = match head.trim().strip_prefix("ref: ") {
        Some(name) => std::fs::read_to_string(folder.join(name)).ok()?,
        None => head,
    };
    Some(id.trim().to_owned())
}
