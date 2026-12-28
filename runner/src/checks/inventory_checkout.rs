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

/// A worktree at `base` that goes with this value.
#[derive(Debug)]
pub(crate) struct BaseCheckout {
    root: PathBuf,
    base: String,
    /// `None` once the folder has another owner.
    dir: Option<PathBuf>,
}

impl BaseCheckout {
    /// `None` when it cannot be made: the check then tries it again and says why.
    pub(crate) fn new(root: &Path, base: &str) -> Option<Self> {
        Some(Self {
            root: root.to_path_buf(),
            base: base.to_owned(),
            dir: Some(checkout(root, base).ok()?),
        })
    }

    /// The folder, when it holds `base`. The caller removes it.
    pub(super) fn take(mut self, base: &str) -> Option<PathBuf> {
        self.dir.take_if(|_| self.base == base)
    }
}

impl Drop for BaseCheckout {
    fn drop(&mut self) {
        // A folder that stays is only waste, and the run may already end with an error.
        let removed = self
            .dir
            .take()
            .map(|dir| git::remove_checkout(&self.root, &dir));
        drop(removed);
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

    #[test]
    fn a_checkout_that_nobody_takes_is_removed() {
        let fixture = Fixture::new("inventory-not-taken");
        fixture.git_init();
        let base = fixture.commit("test: base list");
        let root = fixture.root();
        let before = fixture.git(&["worktree", "list", "--porcelain"]);
        let list = || fixture.git(&["worktree", "list", "--porcelain"]);
        drop(BaseCheckout::new(root, &base).unwrap());
        assert_eq!(list(), before);
        let other = BaseCheckout::new(root, &base).unwrap();
        assert_eq!(other.take("another commit"), None);
        assert_eq!(list(), before);
        let dir = BaseCheckout::new(root, &base).unwrap().take(&base).unwrap();
        assert!(dir.is_dir());
        git::remove_checkout(root, &dir).unwrap();
        assert_eq!(list(), before);
    }
}
