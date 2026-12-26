//! Where a test can stop the store: before and after each operation on a file.

use std::cell::Cell;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The step at which a child process stops, and the file that tells its parent so.
pub(super) const STOP_AT: &str = "HARNESS_TEST_STORE_STOP_AT";
pub(super) const STOPPED: &str = "HARNESS_TEST_STORE_STOPPED";

/// What a step of this thread does.
#[derive(Clone, Copy, Debug)]
pub(super) enum Plan {
    /// Nothing, and nobody counts.
    Pass,
    /// One error, after this many steps.
    FailOnce(usize, io::ErrorKind),
    /// Errors from there on, as on a full disk.
    FailFrom(usize, io::ErrorKind),
}

thread_local! {
    static PLAN: Cell<Plan> = const { Cell::new(Plan::Pass) };
    static SEEN: Cell<usize> = const { Cell::new(0) };
}

static STEPS: AtomicUsize = AtomicUsize::new(0);

/// Runs `work` under `plan`. True when the plan made an error.
pub(super) fn with(plan: Plan, work: impl FnOnce()) -> bool {
    PLAN.set(plan);
    SEEN.set(0);
    work();
    PLAN.set(Plan::Pass);
    match plan {
        Plan::Pass => false,
        Plan::FailOnce(at, _) | Plan::FailFrom(at, _) => SEEN.get() > at,
    }
}

/// Called by the store before and after each operation on a file.
pub(in crate::store) fn step() -> io::Result<()> {
    stop_child()?;
    let seen = SEEN.get();
    SEEN.set(seen + 1);
    match PLAN.get() {
        Plan::FailOnce(at, kind) if seen == at => Err(kind.into()),
        Plan::FailFrom(at, kind) if seen >= at => Err(kind.into()),
        Plan::Pass | Plan::FailOnce(..) | Plan::FailFrom(..) => Ok(()),
    }
}

/// In a child process that shall stop here: says so and waits to be killed.
fn stop_child() -> io::Result<()> {
    let Some(at) = std::env::var_os(STOP_AT) else {
        return Ok(());
    };
    let now = STEPS.fetch_add(1, Ordering::SeqCst);
    if at.to_str().and_then(|at| at.parse().ok()) == Some(now) {
        std::fs::write(std::env::var_os(STOPPED).unwrap_or_default(), "")?;
        loop {
            std::thread::park();
        }
    }
    Ok(())
}
