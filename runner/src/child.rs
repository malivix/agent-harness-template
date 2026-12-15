//! Bounded waits for a direct child process.

use std::process::{Child, ExitStatus};
use std::time::{Duration, Instant};

/// Time between checks after the first interval.
pub(crate) const POLL: Duration = Duration::from_millis(10);

/// Maximum time for the OS helper to signal a group or for a killed child to exit.
pub(crate) const CLEANUP_LIMIT: Duration = Duration::from_secs(1);

/// Cleanup can still reap at the deadline. No group signal follows this poll.
pub(crate) fn poll(
    child: &mut Child,
    start: Instant,
    limit: Duration,
) -> std::io::Result<Option<ExitStatus>> {
    match poll_before_reap(child, start, limit, || false)? {
        None => child.try_wait(),
        status => Ok(status),
    }
}

/// Check the clock before each attempt to reap. At expiry the caller still owns
/// the leader's ID and can signal its group, even if the leader exited first.
pub(crate) fn poll_before_reap(
    child: &mut Child,
    start: Instant,
    limit: Duration,
    is_cancelled: impl Fn() -> bool,
) -> std::io::Result<Option<ExitStatus>> {
    poll_until(
        || {
            if is_cancelled() {
                Duration::ZERO
            } else {
                limit.saturating_sub(start.elapsed())
            }
        },
        || child.try_wait(),
        std::thread::sleep,
    )
}

pub(crate) fn poll_until<T>(
    mut remaining: impl FnMut() -> Duration,
    mut try_wait: impl FnMut() -> std::io::Result<Option<T>>,
    mut pause: impl FnMut(Duration),
) -> std::io::Result<Option<T>> {
    // Check short commands at 1 and 4 ms within the first 10 ms interval.
    // Longer builds cost at most two extra checks, regardless of duration.
    let initial = remaining();
    let mut first = [Duration::from_millis(1), Duration::from_millis(4), POLL].into_iter();
    while !remaining().is_zero() {
        if let Some(status) = try_wait()? {
            return Ok(Some(status));
        }
        let left = remaining();
        if left.is_zero() {
            break;
        }
        // A late wake can pass more than one checkpoint.
        let elapsed = initial.saturating_sub(left);
        let wait = first
            .find(|&at| at > elapsed)
            .map_or(POLL, |at| at.saturating_sub(elapsed));
        pause(wait.min(left));
    }
    Ok(None)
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

#[cfg(test)]
mod tests {
    use super::{Duration, poll_until};
    use std::cell::Cell;

    // A logical clock keeps the deadline independent of host load.
    fn finish_at(exit_ms: u64, limit_ms: u64) -> (Result<Option<u128>, std::io::ErrorKind>, usize) {
        let clock = Cell::new(Duration::ZERO);
        let mut attempts = 0;
        let result = poll_until(
            || Duration::from_millis(limit_ms).saturating_sub(clock.get()),
            || {
                attempts += 1;
                let now = clock.get();
                Ok((now >= Duration::from_millis(exit_ms)).then_some(now.as_millis()))
            },
            |wait| {
                clock.set(clock.get() + wait);
                assert!(clock.get() <= Duration::from_millis(limit_ms));
            },
        );
        (result.map_err(|error| error.kind()), attempts)
    }

    #[test]
    fn short_commands_can_finish_before_the_first_ten_milliseconds() {
        assert_eq!(finish_at(1, 5), (Ok(Some(1)), 2));
        assert_eq!(finish_at(3, 5), (Ok(Some(4)), 3));
    }

    #[test]
    fn long_commands_keep_the_ten_millisecond_interval() {
        assert_eq!(finish_at(999, 1100), (Ok(Some(1000)), 103));
    }

    #[test]
    fn expiry_reserves_the_child_for_cleanup() {
        assert_eq!(finish_at(3, 3), (Ok(None), 2));
        assert_eq!(finish_at(4, 4), (Ok(None), 2));
    }

    #[test]
    fn checking_the_child_can_use_the_last_millisecond() {
        let left = Cell::new(Duration::from_millis(1));
        let mut pauses = 0;
        let mut attempts = 0;
        let result = poll_until(
            || left.get(),
            || {
                attempts += 1;
                left.set(Duration::ZERO);
                Ok(None::<()>)
            },
            |_| pauses += 1,
        );
        assert_eq!(result.map_err(|error| error.kind()), Ok(None));
        assert_eq!(attempts, 1);
        assert_eq!(pauses, 0);
    }

    #[test]
    fn late_wake_skips_missed_checks_in_the_first_interval() {
        let clock = Cell::new(Duration::ZERO);
        let mut pauses = Vec::new();
        let result = poll_until(
            || Duration::from_secs(1).saturating_sub(clock.get()),
            || Ok((clock.get() >= Duration::from_millis(10)).then_some(clock.get())),
            |wait| {
                pauses.push(wait.as_millis());
                let delay = if pauses.len() == 1 { 8 } else { 0 };
                clock.set(clock.get() + wait + Duration::from_millis(delay));
            },
        );
        assert_eq!(pauses, [1, 1]);
        assert_eq!(
            result.map_err(|error| error.kind()),
            Ok(Some(Duration::from_millis(10)))
        );
    }
}
