//! Each test inventory owns one worktree, even when two jobs list the same commit.

use std::path::{Path, PathBuf};

use crate::config::project::scratch_of;
use crate::exit::HarnessError;
use crate::git;

pub(super) enum Inventory {
    Rust(Option<crate::verify::run_step::Deadline>),
    Language,
}

fn failed(reason: impl std::fmt::Display) -> HarnessError {
    HarnessError::Environment {
        what: format!("inventory-checkout: {reason}\nhelp: check the project scratch folder"),
        install: "use a writable scratch folder for this job".to_owned(),
    }
}

impl Inventory {
    pub(super) fn checkout(self, root: &Path, base: &str) -> Result<PathBuf, HarnessError> {
        let folder = match self {
            Self::Rust(_) => "xtask-merge-base",
            Self::Language => "harness-test-lists",
        };
        let parent = scratch_of(root).join(folder);
        std::fs::create_dir_all(&parent).map_err(failed)?;
        let path = parent.join("base");
        let dir = match self {
            Self::Rust(deadline) => {
                crate::verify::base::reserve_build(root, &path, deadline, failed)?
            }
            Self::Language => git::reserve_checkout(&path).map_err(failed)?,
        };
        let added = match self {
            Self::Rust(_) => git::worktree_add(root, &dir, base),
            Self::Language => git::worktree_add_hookless(root, &dir, base),
        };
        if let Err(error) = added {
            if let Err(cleanup) = discard_owned(root, &dir) {
                return Err(failed(format!("{error} (cleanup failed: {cleanup})")));
            }
            return Err(error);
        }
        Ok(dir)
    }
}

/// Only for a failed add in this run's reservation. A failed hook can leave
/// a registered worktree. Never fall back to deleting it if Git refuses.
pub(super) fn discard_owned(root: &Path, dir: &Path) -> Result<(), HarnessError> {
    if dir.join(".git").try_exists().map_err(failed)? {
        return git::remove_checkout(root, dir);
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    #[test]
    fn rust_inventory_repeats_paths_without_reusing_outputs() {
        let fixture = Fixture::new("rust-inventory-path");
        fixture.git_init();
        fixture.write("version", "one");
        let base = fixture.commit("test: first snapshot");
        let root = fixture.root();
        let first = Inventory::Rust(None).checkout(root, &base).unwrap();
        std::fs::create_dir(first.join(".harness-cargo")).unwrap();
        std::fs::write(first.join(".harness-cargo/stale"), "stale").unwrap();
        git::remove_checkout(root, &first).unwrap();

        fixture.write("version", "two");
        let next = fixture.commit("test: next snapshot");
        let second = Inventory::Rust(None).checkout(root, &next).unwrap();
        assert_eq!(first, second);
        assert!(!second.join(".harness-cargo").exists());
        assert_eq!(
            std::fs::read_to_string(second.join("version")).unwrap(),
            "two"
        );
        git::remove_checkout(root, &second).unwrap();
    }

    #[test]
    fn rust_inventory_preserves_occupied_and_registered_paths() {
        let fixture = Fixture::new("rust-inventory-busy");
        fixture.git_init();
        fixture.write("version", "one");
        let base = fixture.commit("test: snapshot");
        let root = fixture.root();
        let path = Inventory::Rust(None).checkout(root, &base).unwrap();
        git::remove_checkout(root, &path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let other = Inventory::Rust(None).checkout(root, &base).unwrap();
        git::remove_checkout(root, &other).unwrap();
        std::fs::remove_dir(&path).unwrap();

        git::worktree_add(root, &path, &base).unwrap();
        std::fs::remove_dir_all(&path).unwrap();
        let before = git::worktree::worktrees(root).unwrap();
        let fresh = Inventory::Rust(None).checkout(root, &base).unwrap();
        assert_ne!(fresh, path);
        git::remove_checkout(root, &fresh).unwrap();
        assert_eq!(git::worktree::worktrees(root).unwrap(), before);
        assert!(!path.exists());
    }

    #[test]
    fn inventory_reserves_two_live_checkouts_per_lister() {
        let fixture = Fixture::new("inventory-two-jobs");
        fixture.git_init();
        fixture.write("cases", "gone");
        let base = fixture.commit("test: base list");
        let root = fixture.root();
        let before = fixture.git(&["worktree", "list", "--porcelain"]);
        for pair in [
            [Inventory::Rust(None), Inventory::Rust(None)],
            [Inventory::Language, Inventory::Language],
        ] {
            let [first, second] = pair.map(|kind| kind.checkout(root, &base).unwrap());
            assert_ne!(first, second);
            git::remove_checkout(root, &second).unwrap();
            assert_eq!(
                std::fs::read_to_string(first.join("cases")).unwrap(),
                "gone"
            );
            git::remove_checkout(root, &first).unwrap();
            assert_eq!(fixture.git(&["worktree", "list", "--porcelain"]), before);
        }
    }
}
