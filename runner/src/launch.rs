//! Keep a child from inheriting another command's open pipe.

use std::io;
use std::process::{Child, Command, Output, Stdio};

#[cfg(any(target_os = "macos", test))]
fn during_start<T>(lock: &std::sync::Mutex<()>, start: impl FnOnce() -> T) -> T {
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    start()
}

#[cfg(test)]
thread_local! {
    pub(crate) static STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// On macOS pipe creation and setting close-on-exec can be separate operations.
/// A batch reader started in that gap can hold a writer open forever. Release
/// the lock before any reads or waits. Linux creates the pipes atomically.
pub(crate) fn spawn(command: &mut Command) -> io::Result<Child> {
    #[cfg(test)]
    STARTS.set(STARTS.get() + 1);
    #[cfg(target_os = "macos")]
    {
        static START: std::sync::Mutex<()> = std::sync::Mutex::new(());
        during_start(&START, || command.spawn())
    }
    #[cfg(not(target_os = "macos"))]
    command.spawn()
}

/// Preserve the configured streams and wait outside the start lock.
pub(crate) fn status(command: &mut Command) -> io::Result<std::process::ExitStatus> {
    spawn(command)?.wait()
}

/// Start a reader that accepts requests on its input.
pub(crate) fn batch(command: &mut Command) -> io::Result<Child> {
    spawn(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )
}

/// Start a single request and capture both output streams.
pub(crate) fn capture(command: &mut Command) -> io::Result<Child> {
    spawn(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )
}

/// Collect both streams after releasing the start lock.
pub(crate) fn output(command: &mut Command) -> io::Result<Output> {
    capture(command)?.wait_with_output()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, TryLockError};

    #[test]
    fn only_pipe_creation_and_child_start_are_exclusive() {
        let lock = Mutex::new(());
        let result = during_start(&lock, || {
            assert!(matches!(lock.try_lock(), Err(TryLockError::WouldBlock)));
            Err::<(), _>("failed to start")
        });
        assert_eq!(result, Err("failed to start"));
        let _released = lock.try_lock().unwrap();
    }

    #[test]
    fn bounded_and_unbounded_listings_use_the_same_start_path() {
        use crate::verify::run_step::{Deadline, Listing, capture_output};
        let deadline = Deadline {
            start: std::time::Instant::now(),
            limit: std::time::Duration::MAX,
            place: crate::verify::plan::Place::Local,
        };
        let before = STARTS.get();
        for limit in [None, Some(deadline)] {
            let mut git = crate::fixture::git_command();
            let answer = capture_output(git.arg("--version"), limit).unwrap();
            assert!(matches!(answer, Listing::Output(out) if out.status == Some(0)));
        }
        assert_eq!(STARTS.get() - before, 2);
    }

    #[test]
    fn a_live_reader_does_not_block_another_answer_or_its_error() {
        let git = crate::fixture::git_command;
        let mut reader = batch(git().args(["hash-object", "--stdin"])).unwrap();
        let ok = output(git().arg("--version")).unwrap();
        let bad = output(git().arg("--invalid-option-for-test")).unwrap();
        assert!(reader.try_wait().unwrap().is_none());
        let hash = reader.wait_with_output().unwrap();
        assert!(hash.status.success() && !hash.stdout.is_empty());
        assert!(ok.status.success() && !ok.stdout.is_empty());
        assert!(!bad.status.success() && !bad.stderr.is_empty());
    }
}
