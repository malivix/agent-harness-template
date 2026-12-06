//! Names the checkout a reporting hook serves, and its files under `.harness/state/`.

use std::path::{Path, PathBuf};

/// The folder that `cargo xtask workon` puts worktrees in.
const WORKTREES: &str = ".worktrees";

/// The slug of the main checkout.
const MAIN: &str = "main";

/// The state folder under the main checkout.
const STATE: &str = ".harness/state";

/// The name of a worktree's files under `.harness/state/`.
///
/// It is the folder name of a worktree that sits in a `.worktrees/` folder, and `main` for
/// any other checkout.
#[must_use]
pub fn worktree_slug(worktree_root: &Path) -> String {
    let in_worktrees = worktree_root
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == WORKTREES);
    match worktree_root.file_name() {
        Some(name) if in_worktrees => name.to_string_lossy().into_owned(),
        Some(_) | None => MAIN.to_owned(),
    }
}

/// The folder `.harness/state/` of the main checkout `root`.
#[must_use]
pub fn state_dir(root: &Path) -> PathBuf {
    root.join(STATE)
}

/// The nearest folder at or above `folder` that holds a `.git` file or folder.
///
/// The walk is lexical and reads only the file system, so it never runs git.
#[must_use]
pub fn checkout_root(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|dir| std::fs::symlink_metadata(dir.join(".git")).is_ok())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_of_a_worktree_is_its_folder_name() {
        assert_eq!(worktree_slug(Path::new("/r/.worktrees/feat-x")), "feat-x");
    }

    #[test]
    fn slug_of_the_main_checkout_is_main() {
        assert_eq!(worktree_slug(Path::new("/r/nexo")), "main");
        assert_eq!(worktree_slug(Path::new("/")), "main");
        assert_eq!(worktree_slug(Path::new("/r/other/feat-x")), "main");
    }

    #[test]
    fn state_dir_sits_under_the_main_checkout() {
        assert_eq!(state_dir(Path::new("/r")), Path::new("/r/.harness/state"));
    }
}
