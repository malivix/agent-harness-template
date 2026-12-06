//! Runs a program with a time limit, its output sent to files.
//!
//! A log file that cannot be made never stops the run: a temp pair, then no capture, stands in.
//!
//! The output goes to files, not pipes, so no thread has to drain a pipe while the hook polls
//! the child. On Unix the child leads its own process group, and the limit kills the group.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How a child program, such as rustfmt or `cargo xtask doctor`, ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateOutcome {
    /// The child exited with this code. A child ended by a signal counts as `-1`.
    Exited(i32),
    /// The child could not start.
    FailedToStart,
    /// The child ran past the limit and was killed.
    TimedOut,
}

/// How often the hook checks whether the child ended.
const POLL: Duration = Duration::from_millis(50);

/// How a limited run ended, and what it printed.
#[derive(Debug)]
pub struct Ran {
    /// How the child ended.
    pub outcome: GateOutcome,
    /// The child's stdout bytes.
    pub stdout: Vec<u8>,
    /// The child's stderr bytes.
    pub stderr: Vec<u8>,
    /// False when no log file could be made, so the output went nowhere.
    pub captured: bool,
}

impl Ran {
    /// The child's stdout as lossy UTF-8.
    #[must_use]
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// The child's stderr as lossy UTF-8.
    #[must_use]
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// The files that take a child's output.
struct Logs {
    out: PathBuf,
    err: PathBuf,
    /// True for the temp-dir pair, which is removed after it is read.
    temp: bool,
}

/// `program` with `args` in `cwd`, with stdin closed. No shell runs it.
#[must_use]
pub fn program(program: &str, args: &[&str], cwd: &Path) -> Command {
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).stdin(Stdio::null());
    command
}

/// Runs `command` and kills it once `limit` passes.
///
/// Its stdout and stderr go to `<logs>.stdout` and `<logs>.stderr`. When those cannot be made,
/// for example because `.harness/state` is a file, a pair in the temp folder takes them, and
/// when that fails too the output is dropped. The child runs in each case: a setup problem of
/// the hook never skips the gate.
#[must_use]
pub fn run_limited(mut command: Command, logs: &Path, limit: Duration) -> Ran {
    let logs = if let Some((logs, out, err)) = open_logs(logs) {
        command.stdout(out).stderr(err);
        Some(logs)
    } else {
        command.stdout(Stdio::null()).stderr(Stdio::null());
        None
    };
    own_group(&mut command);
    let outcome = command
        .spawn()
        .map_or(GateOutcome::FailedToStart, |child| wait(child, limit));
    let Some(logs) = logs else {
        return Ran {
            outcome,
            stdout: Vec::new(),
            stderr: Vec::new(),
            captured: false,
        };
    };
    let ran = Ran {
        outcome,
        stdout: std::fs::read(&logs.out).unwrap_or_default(),
        stderr: std::fs::read(&logs.err).unwrap_or_default(),
        captured: true,
    };
    if logs.temp {
        let _out = std::fs::remove_file(&logs.out);
        let _err = std::fs::remove_file(&logs.err);
    }
    ran
}

/// The log pair at `logs`, else a pair in the temp folder named by the process id, else
/// `None`.
fn open_logs(logs: &Path) -> Option<(Logs, File, File)> {
    let open = |path: &Path, temp: bool| {
        if temp {
            open_private(path)
        } else {
            File::create(path).ok()
        }
    };
    let create = |base: &Path, temp: bool| {
        let pair = Logs {
            out: suffixed(base, "stdout"),
            err: suffixed(base, "stderr"),
            temp,
        };
        let out = open(&pair.out, temp)?;
        let Some(err) = open(&pair.err, temp) else {
            if temp {
                let _out = std::fs::remove_file(&pair.out);
            }
            return None;
        };
        Some((pair, out, err))
    };
    create(logs, false).or_else(|| {
        let name = logs.file_name()?.to_string_lossy().into_owned();
        let temp = std::env::temp_dir().join(format!("xtask-hook-{}-{name}", std::process::id()));
        create(&temp, true)
    })
}

/// Polls `child` until it ends or `limit` passes. A child ended by a signal exits `-1`.
fn wait(mut child: Child, limit: Duration) -> GateOutcome {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return GateOutcome::Exited(status.code().unwrap_or(-1)),
            Ok(None) if started.elapsed() >= limit => {
                kill(&mut child);
                return GateOutcome::TimedOut;
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(_) => {
                kill(&mut child);
                return GateOutcome::FailedToStart;
            }
        }
    }
}

/// Kills the child's process group on Unix, then the child, and reaps it.
fn kill(child: &mut Child) {
    if cfg!(unix) {
        let group = format!("-{}", child.id());
        let _status = Command::new("kill")
            .args(["-s", "KILL", "--", &group])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _killed = child.kill();
    let _reaped = child.wait();
}

#[cfg(unix)]
fn own_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(not(unix))]
fn own_group(_command: &mut Command) {}

/// Creates one temp log file. It must be new and, on Unix, private to the owner, so a
/// symlink planted in the shared temp folder is never followed.
fn open_private(path: &Path) -> Option<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    private(&mut options);
    options.open(path).ok()
}

#[cfg(unix)]
fn private(options: &mut std::fs::OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(0o600);
}

#[cfg(not(unix))]
fn private(_options: &mut std::fs::OpenOptions) {}

/// Removes the log pair at `logs`, for output that holds a file's text.
pub fn remove_logs(logs: &Path) {
    let _out = std::fs::remove_file(suffixed(logs, "stdout"));
    let _err = std::fs::remove_file(suffixed(logs, "stderr"));
}

fn suffixed(logs: &Path, suffix: &str) -> PathBuf {
    let mut name = logs.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}
