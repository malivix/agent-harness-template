//! Wait for command output, diagnostics and exit under one deadline.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use super::{Deadline, prepare_group, stop_unreaped, wait};
use crate::checks::ProgramOutput;
use crate::exit::HarnessError;
use crate::output::Relay;

/// Only a spawn failure can mean that an optional tool is missing.
pub(crate) enum Listing {
    Output(ProgramOutput),
    StartError(io::Error),
}

const STREAM_BYTES: u64 = 128 * 1024 * 1024;

type Stream = Receiver<io::Result<Vec<u8>>>;

/// Both pipes must drain concurrently. Only the caller holds the child handle.
fn reader(pipe: Option<impl Read + Send + 'static>, relay: Option<Relay>) -> io::Result<Stream> {
    let pipe = pipe.ok_or_else(|| io::Error::other("missing output pipe"))?;
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        if let Some(target) = relay {
            let result = target.copy(pipe);
            drop(send.try_send(result.map(|()| Vec::new())));
            return;
        }
        let mut bytes = Vec::new();
        let result = match pipe.take(STREAM_BYTES + 1).read_to_end(&mut bytes) {
            Err(error) => Err(error),
            Ok(count) if count as u64 > STREAM_BYTES => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "an output stream exceeded 128 MiB",
            )),
            Ok(_) => Ok(bytes),
        };
        drop(send.try_send(result));
    })?;
    Ok(receive)
}

fn streams(
    child: &mut Child,
    deadline: Deadline,
    mode: OutputMode,
) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let out = reader(
        child.stdout.take(),
        (mode == OutputMode::Stream).then_some(Relay::Stdout),
    )?;
    let err = reader(
        child.stderr.take(),
        (mode == OutputMode::Stream).then_some(Relay::Stderr),
    )?;
    let receive = |stream: Stream| {
        let left = deadline.limit.saturating_sub(deadline.start.elapsed());
        stream.recv_timeout(left).map_err(|error| match error {
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("output reader stopped"),
            mpsc::RecvTimeoutError::Timeout => {
                io::Error::new(io::ErrorKind::TimedOut, "command timed out before EOF")
            }
        })?
    };
    Ok((receive(out)?, receive(err)?))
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
    let Some(deadline) = deadline else {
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
    Stream,
}

/// Keep both streams open until EOF. Relay build progress without storing the log.
pub(crate) fn bounded_output(
    command: &mut Command,
    deadline: Deadline,
    mode: OutputMode,
) -> io::Result<Listing> {
    check_time(deadline)?;
    if mode == OutputMode::Capture || deadline.place == crate::verify::plan::Place::Ci {
        command.stdin(Stdio::null());
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let group = prepare_group(command, deadline.place);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(Listing::StartError(error)),
    };
    let (stdout, stderr) = streams(&mut child, deadline, mode).map_err(|error| {
        let (_, note) = stop_unreaped(&mut child, deadline.start, group);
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
