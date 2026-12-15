//! One local `verify` at a time per checkout.
//!
//! An agent and a user can each start a `verify` in one checkout at the same time. Both share
//! the checkout's `target/` folder, where test fixtures are deleted and rebuilt by name. Two
//! runs then break each other's fixtures. The lock makes the later run wait.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use crate::exit::HarnessError;
use crate::output;
use crate::verify::cancellation;

/// Held for the whole run. Dropping it releases the lock.
#[derive(Debug)]
pub(super) struct RunLock {
    _file: File,
}

/// Keep the lock beside the run archive. A step can change the scratch setting
/// or rebuild the target folder. Neither operation may replace the lock.
fn lock_path(root: &Path) -> PathBuf {
    root.join(".artifacts").join("verify.lock")
}

fn open(root: &Path) -> Result<File, HarnessError> {
    let path = lock_path(root);
    let failed = |error: std::io::Error| HarnessError::Environment {
        what: format!("cannot open {}: {error}", path.display()),
        install: "check that the checkout folder is writable".to_owned(),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(failed)
}

fn lock_error(root: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot lock {}: {error}", lock_path(root).display()),
        install: if error.kind() == std::io::ErrorKind::TimedOut {
            "wait for the other run or use a separate checkout"
        } else {
            "check that the file system supports file locks"
        }
        .to_owned(),
    }
}

/// Takes the lock when it is free. `None` means another run holds it.
fn try_acquire(root: &Path) -> Result<Option<RunLock>, HarnessError> {
    let file = open(root)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(RunLock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(lock_error(root, &error)),
    }
}

/// Takes the lock, waiting while another `verify` in this checkout holds it.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the lock file cannot be opened or locked.
pub(super) fn acquire(root: &Path) -> Result<RunLock, HarnessError> {
    cancellation::check()?;
    if let Some(lock) = try_acquire(root)? {
        cancellation::check()?;
        return Ok(lock);
    }
    output::error_line("verify: another verify runs in this checkout; waiting for it").map_err(
        |error| HarnessError::Environment {
            what: format!("cannot write to stderr: {error}"),
            install: "keep stderr open".to_owned(),
        },
    )?;
    let file = open(root)?;
    let held = cancellation::wait_for_lock(&file, cancellation::Lock::Checkout);
    cancellation::check()?;
    held.map_err(|error| lock_error(root, &error))?;
    Ok(RunLock { _file: file })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Fixture;

    /// The fixture name holds the process id. `cargo test` and the coverage run of one checkout
    /// share `target/xtask-fixtures/`. With a fixed name, one process could hold this lock file
    /// while the other checked that it was free.
    #[test]
    fn a_second_run_waits_while_the_first_holds_the_lock() {
        let fixture = Fixture::new(&format!("run_lock_second_run_{}", std::process::id()));
        let first = try_acquire(fixture.root()).unwrap();
        assert!(first.is_some(), "the first run takes the lock");
        assert!(
            try_acquire(fixture.root()).unwrap().is_none(),
            "a second run must not start while the first holds the lock"
        );
        drop(first);
        // A blocking acquire, not `try_acquire`. On Linux a test thread that spawns a process
        // gives the child a copy of each file descriptor, and the child shares each open file
        // description until `exec` closes it. A lock dropped in that window stays held until
        // then, so a non-blocking try can fail. The blocking lock returns once it comes free.
        assert!(
            acquire(fixture.root()).is_ok(),
            "the lock is free once the first run ends"
        );
        std::fs::remove_dir_all(fixture.root()).unwrap();
    }
}
