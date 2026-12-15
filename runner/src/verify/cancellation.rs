//! Keep the verification group owner alive when the caller stops the CLI.
//!
//! The CLI holds one end of a socket until the verifier exits. Only the
//! verifier owns the step handles. It can stop each group before reaping
//! the leader, even if the CLI received an uncatchable signal.

use crate::exit::HarnessError;

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Clone, Copy)]
enum Mode {
    Local,
    Ci,
}

pub(crate) struct Diagnostics {
    pub(crate) cancelled: &'static str,
    pub(crate) group_timeout: &'static str,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix {
    use super::Mode;
    use std::io::{self, Read};
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, ExitCode};
    use std::sync::OnceLock;

    pub(super) struct Parent {
        socket: UnixStream,
        pub(super) mode: Mode,
    }

    pub(super) static PARENT: OnceLock<Parent> = OnceLock::new();
    const WORKER: &str = "harness:ci-verifier";

    /// Start one verifier for CI or a local opt-in. Return its status to the caller.
    /// The verifier itself returns `None` and runs the normal command.
    ///
    /// # Errors
    ///
    /// Returns an error if the control socket or the verifier fails to start.
    pub fn supervise(args: &[String]) -> io::Result<Option<ExitCode>> {
        if args.first().is_none_or(|s| s != "verify") {
            return Ok(None);
        }
        let mode = if args.iter().any(|s| s == "--ci") {
            Mode::Ci
        } else if std::env::var_os("HARNESS_SUPERVISE_LOCAL").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            Mode::Local
        } else {
            return Ok(None);
        };
        if std::env::args_os()
            .next()
            .is_some_and(|name| name == WORKER)
        {
            let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
            socket.peer_addr()?;
            socket.set_nonblocking(true)?;
            PARENT
                .set(Parent { socket, mode })
                .map_err(|_socket| io::Error::other("duplicate verifier parent"))?;
            return Ok(None);
        }
        let (parent, worker) = UnixStream::pair()?;
        let status = Command::new(std::env::current_exe()?)
            .arg0(WORKER)
            .args(args)
            .process_group(0)
            .stdin(OwnedFd::from(worker))
            .status()?;
        drop(parent);
        Ok(Some(
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .map_or(ExitCode::FAILURE, ExitCode::from),
        ))
    }

    pub(super) fn is_cancelled() -> bool {
        PARENT.get().is_some_and(|parent| {
            let mut socket = &parent.socket;
            // The parent never sends data. Recheck a transient interruption
            // on the next poll. Treat any other error as a dropped parent.
            !matches!(socket.read(&mut [0]), Err(error) if matches!(
                error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ))
        })
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::supervise;

pub(crate) fn is_supervised() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::PARENT.get().is_some();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    false
}

fn is_local() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::PARENT
        .get()
        .is_some_and(|parent| matches!(parent.mode, Mode::Local));
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    false
}

pub(crate) fn diagnostics() -> Diagnostics {
    if is_local() {
        Diagnostics {
            cancelled: "local verification cancelled",
            group_timeout: "local-group-timeout",
        }
    } else {
        Diagnostics {
            cancelled: "CI verification cancelled",
            group_timeout: "ci-group-timeout",
        }
    }
}

pub(crate) fn is_cancelled() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    return unix::is_cancelled();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    false
}

pub(crate) fn check() -> Result<(), HarnessError> {
    if is_cancelled() {
        return Err(HarnessError::Environment {
            what: diagnostics().cancelled.to_owned(),
            install: "run verification in a fresh checkout".to_owned(),
        });
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Lock {
    Checkout,
    Ledger(std::time::Instant),
}

/// Keep verification setup and ledger waits separate from the step deadlines.
/// A supervised CLI can exit while another process still holds the file.
pub(crate) fn wait_for_lock(file: &std::fs::File, lock: Lock) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::time::{Duration, Instant};
    if !is_local() {
        return file.lock();
    }
    let limit = Duration::from_secs(u64::from(crate::config::gates::FAST_DEADLINE_S));
    // Checkout contention was reported by the caller before opening the file.
    // The full report shares one clock. An uncontended write needs no wait.
    let try_now = || match file.try_lock() {
        Ok(()) => Ok(Some(())),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    };
    let (start, name) = match lock {
        Lock::Checkout => (Instant::now(), "checkout"),
        Lock::Ledger(start) => {
            if is_cancelled() {
                return Err(Error::new(ErrorKind::Interrupted, diagnostics().cancelled));
            }
            if try_now()?.is_some() {
                return Ok(());
            }
            if start.elapsed() < limit {
                crate::output::error_line("verify: waiting for the ledger lock")?;
            }
            (start, "ledger")
        }
    };
    let result = crate::child::poll_until(
        || {
            if is_cancelled() {
                Duration::ZERO
            } else {
                limit.saturating_sub(start.elapsed())
            }
        },
        try_now,
        std::thread::sleep,
    )?;
    if is_cancelled() {
        return Err(Error::new(ErrorKind::Interrupted, diagnostics().cancelled));
    }
    result.ok_or_else(|| {
        Error::new(
            ErrorKind::TimedOut,
            format!("{name} lock timeout after {} s", limit.as_secs()),
        )
    })
}
