//! Each test inventory owns one worktree, even when two jobs list the same commit.

use std::path::{Path, PathBuf};

use crate::config::project::scratch_of;
use crate::exit::HarnessError;
use crate::git;

pub(super) enum Inventory {
    Rust,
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
            Self::Rust => "xtask-merge-base",
            Self::Language => "harness-test-lists",
        };
        let parent = scratch_of(root).join(folder);
        std::fs::create_dir_all(&parent).map_err(failed)?;
        let dir = git::reserve_checkout(&parent.join("base")).map_err(failed)?;
        let added = match self {
            Self::Rust => git::worktree_add(root, &dir, base),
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
    fn inventory_reserves_two_live_checkouts_per_lister() {
        let fixture = Fixture::new("inventory-two-jobs");
        fixture.git_init();
        fixture.write("cases", "gone");
        let base = fixture.commit("test: base list");
        let root = fixture.root();
        let before = fixture.git(&["worktree", "list", "--porcelain"]);
        for pair in [
            [Inventory::Rust, Inventory::Rust],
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
