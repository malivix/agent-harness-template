//! Each test inventory owns one worktree, even when two jobs list the same commit.

use std::path::{Path, PathBuf};

use crate::config::project::scratch_of;
use crate::exit::HarnessError;
use crate::git;

fn failed(reason: impl std::fmt::Display) -> HarnessError {
    HarnessError::Environment {
        what: format!("inventory-checkout: {reason}\nhelp: check the project scratch folder"),
        install: "use a writable scratch folder for this job".to_owned(),
    }
}

/// A new worktree at `base`. The caller removes it.
pub(super) fn checkout(root: &Path, base: &str) -> Result<PathBuf, HarnessError> {
    let parent = scratch_of(root).join("harness-test-lists");
    std::fs::create_dir_all(&parent).map_err(failed)?;
    let dir = git::reserve_checkout(&parent.join("base")).map_err(failed)?;
    if let Err(error) = git::worktree_add_neutral(root, &dir, base) {
        if let Err(cleanup) = discard_owned(root, &dir) {
            return Err(failed(format!("{error} (cleanup failed: {cleanup})")));
        }
        return Err(error);
    }
    Ok(dir)
}

/// Only for a failed add in this run's reservation. A stopped Git can leave
/// a registered worktree. Never fall back to deleting it if Git refuses.
fn discard_owned(root: &Path, dir: &Path) -> Result<(), HarnessError> {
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
    fn two_jobs_have_their_own_checkout() {
        let fixture = Fixture::new("inventory-two-jobs");
        fixture.git_init();
        fixture.write("cases", "gone");
        let base = fixture.commit("test: base list");
        let root = fixture.root();
        let before = fixture.git(&["worktree", "list", "--porcelain"]);
        let [first, second] = [(); 2].map(|()| checkout(root, &base).unwrap());
        assert_ne!(first, second);
        git::remove_checkout(root, &second).unwrap();
        let cases = std::fs::read_to_string(first.join("cases")).unwrap();
        assert_eq!(cases, "gone");
        git::remove_checkout(root, &first).unwrap();
        assert_eq!(fixture.git(&["worktree", "list", "--porcelain"]), before);
    }
}
