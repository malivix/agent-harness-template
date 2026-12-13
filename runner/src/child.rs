//! Bounded waits for a direct child process.

use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

/// How often the runner asks whether the step has ended.
const POLL: Duration = Duration::from_millis(10);

/// Maximum time for the OS helper to signal a group or for a killed child to exit.
pub(crate) const CLEANUP_LIMIT: Duration = Duration::from_secs(1);

/// None means the deadline passed while the process was still alive.
pub(crate) fn poll(
    child: &mut Child,
    start: Instant,
    limit: Duration,
) -> std::io::Result<Option<ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Ok(None);
        }
        std::thread::sleep(POLL.min(left));
    }
}

/// Signal and reap the program without an unbounded wait.
pub(crate) fn stop_child(child: &mut Child) -> std::io::Result<()> {
    let killed = child.kill();
    match poll(child, Instant::now(), CLEANUP_LIMIT) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => {
            killed?;
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "could not reap the killed child",
            ))
        }
        Err(error) => Err(std::io::Error::other(format!(
            "could not reap the child: {error}"
        ))),
    }
}
