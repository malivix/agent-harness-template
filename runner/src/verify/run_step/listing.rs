//! Wait for command output, diagnostics and exit under one deadline.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, SyncSender};

use super::{Deadline, prepare_group, stop_unreaped, wait};
use crate::checks::ProgramOutput;
use crate::exit::HarnessError;
use crate::output;

/// Only a spawn failure can mean that an optional tool is missing.
pub(crate) enum Listing {
    Output(ProgramOutput),
    StartError(io::Error),
}

const STREAM_BYTES: usize = 128 * 1024 * 1024;

enum Pipe {
    Stdout,
    Stderr,
}

/// Both pipes must drain concurrently. Only the caller holds the child handle.
fn reader(
    pipe: Option<impl Read + Send + 'static>,
    name: Pipe,
    mode: OutputMode,
    send: SyncSender<io::Result<(Pipe, Vec<u8>)>>,
) -> io::Result<()> {
    let pipe = pipe.ok_or_else(|| io::Error::other("missing output pipe"))?;
    std::thread::Builder::new().spawn(move || {
        let result = read_pipe(pipe, mode).map(|data| (name, data));
        drop(send.send(result));
    })?;
    Ok(())
}

fn read_pipe(pipe: impl Read, mode: OutputMode) -> io::Result<Vec<u8>> {
    if mode == OutputMode::Stream {
        output::relay_diagnostics(pipe)?;
        return Ok(Vec::new());
    }
    // Reading through EOF with read_to_end can double a full 128 MiB
    // buffer just to discover that the stream ended. Probe in a fixed block.
    let mut pipe = pipe.take(STREAM_BYTES as u64 + 1);
    let mut block = [0; 8192];
    let mut bytes = Vec::new();
    loop {
        let count = match pipe.read(&mut block) {
            Ok(0) => return Ok(bytes),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let len = bytes.len() + count;
        if len > STREAM_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "an output stream exceeded 128 MiB",
            ));
        }
        if len > bytes.capacity() {
            bytes
                .try_reserve_exact(len.next_power_of_two() - bytes.len())
                .map_err(|error| io::Error::new(io::ErrorKind::OutOfMemory, error))?;
        }
        bytes.extend_from_slice(&block[..count]);
    }
}

/// Report the first failed read even if the other pipe stays open. On
/// success keep stdout and stderr in their original roles, in either order.
fn streams(
    child: &mut Child,
    deadline: Deadline,
    mode: OutputMode,
) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let (send, receive) = mpsc::sync_channel(2);
    reader(child.stdout.take(), Pipe::Stdout, mode, send.clone())?;
    reader(child.stderr.take(), Pipe::Stderr, mode, send)?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    for _ in 0..2 {
        let result = loop {
            let left = deadline.limit.saturating_sub(deadline.start.elapsed());
            let interval = if crate::verify::cancellation::is_supervised() {
                left.min(crate::child::POLL)
            } else {
                left
            };
            if crate::verify::cancellation::is_cancelled() {
                return Err(io::Error::other(
                    crate::verify::cancellation::diagnostics().cancelled,
                ));
            }
            match receive.recv_timeout(interval) {
                Ok(data) => break data?,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::other("output reader stopped"));
                }
                Err(mpsc::RecvTimeoutError::Timeout) if interval < left => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "command timed out before EOF",
                    ));
                }
            }
        };
        match result {
            (Pipe::Stdout, data) => stdout = data,
            (Pipe::Stderr, data) => stderr = data,
        }
    }
    Ok((stdout, stderr))
}

/// A list command with no configured deadline can use the normal process wait.
pub(crate) fn list_output(
    command: &mut Command,
    deadline: Option<Deadline>,
) -> Result<Listing, HarnessError> {
    capture_output(command, deadline).map_err(|error| HarnessError::Environment {
        what: format!("test discovery: {error}"),
        install: "check the step times and the list command in a clean checkout".to_owned(),
    })
}

fn check_time(deadline: Deadline) -> io::Result<()> {
    deadline
        .check()
        .map_err(|error| io::Error::new(io::ErrorKind::TimedOut, error.to_string()))
}

/// Keep the leader unreaped until EOF on both pipes. Its ID still identifies the group
/// if the command exits before a worker closes its copy of stdout or stderr.
pub(crate) fn capture_output(
    command: &mut Command,
    deadline: Option<Deadline>,
) -> io::Result<Listing> {
    // An untimed full check still has to release the group on cancellation.
    let supervised = || {
        crate::verify::cancellation::is_supervised().then(|| Deadline {
            start: std::time::Instant::now(),
            limit: std::time::Duration::MAX,
            place: crate::verify::plan::Place::Ci,
        })
    };
    let Some(deadline) = deadline.or_else(supervised) else {
        return Ok(match command.output() {
            Ok(output) => Listing::Output(ProgramOutput {
                status: output.status.code(),
                stdout: output.stdout,
                stderr: output.stderr,
            }),
            Err(error) => Listing::StartError(error),
        });
    };
    bounded_output(command, deadline, OutputMode::Capture)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputMode {
    Capture,
    /// A supervised CLI reader needs the caller’s input even when redirected.
    CaptureInput,
    Stream,
}

/// Keep both streams open until EOF. Relay build progress without storing the log.
pub(crate) fn bounded_output(
    command: &mut Command,
    deadline: Deadline,
    mode: OutputMode,
) -> io::Result<Listing> {
    check_time(deadline)?;
    if mode == OutputMode::Capture
        || (mode == OutputMode::Stream && deadline.place == crate::verify::plan::Place::Ci)
    {
        command.stdin(Stdio::null());
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let group = prepare_group(command, deadline.place);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(Listing::StartError(error)),
    };
    let (stdout, stderr) = streams(&mut child, deadline, mode).map_err(|error| {
        let (run, note) = stop_unreaped(&mut child, deadline.start, group);
        if let Some(detail) = run.fault {
            return io::Error::other(detail);
        }
        match note {
            Some(note) => io::Error::new(error.kind(), format!("{error}\n{note}")),
            None => error,
        }
    })?;
    let (run, note) = wait(child, deadline.limit, deadline.start, group);
    if run.timed_out {
        let mut detail = String::from("command timed out after EOF");
        if let Some(note) = note {
            detail.push('\n');
            detail.push_str(&note);
        }
        return Err(io::Error::new(io::ErrorKind::TimedOut, detail));
    }
    if let Some(error) = run.fault {
        return Err(io::Error::other(error));
    }
    check_time(deadline)?;
    Ok(Listing::Output(ProgramOutput {
        status: run.output.status,
        stdout,
        stderr,
    }))
}
