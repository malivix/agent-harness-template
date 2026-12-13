//! Wait for the test list, diagnostics and exit under one deadline.

use std::io::{self, Read};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};

use super::{Deadline, prepare_group, stop_unreaped, wait};
use crate::checks::ProgramOutput;
use crate::exit::HarnessError;

/// Only a spawn failure can mean that an optional tool is missing.
pub(crate) enum Listing {
    Output(ProgramOutput),
    StartError(io::Error),
}

const STREAM_BYTES: u64 = 128 * 1024 * 1024;

fn fault(what: impl std::fmt::Display) -> HarnessError {
    HarnessError::Environment {
        what: format!("test discovery: {what}"),
        install: "check the step times and the list command in a clean checkout".to_owned(),
    }
}

type Stream = Receiver<Result<Vec<u8>, HarnessError>>;

/// Both pipes must drain concurrently. Only the caller holds the child handle.
fn reader(pipe: Option<impl Read + Send + 'static>) -> Result<Stream, HarnessError> {
    let pipe = pipe.ok_or_else(|| fault("missing output pipe"))?;
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let mut bytes = Vec::new();
            let result = match pipe.take(STREAM_BYTES + 1).read_to_end(&mut bytes) {
                Err(error) => Err(fault(error)),
                Ok(count) if count as u64 > STREAM_BYTES => {
                    Err(fault("a test list stream exceeded 128 MiB"))
                }
                Ok(_) => Ok(bytes),
            };
            drop(send.try_send(result));
        })
        .map_err(fault)?;
    Ok(receive)
}

fn streams(child: &mut Child, deadline: Deadline) -> Result<(Vec<u8>, Vec<u8>), HarnessError> {
    let out = reader(child.stdout.take())?;
    let err = reader(child.stderr.take())?;
    let receive = |stream: Stream| {
        let left = deadline.limit.saturating_sub(deadline.start.elapsed());
        stream.recv_timeout(left).map_err(|error| match error {
            mpsc::RecvTimeoutError::Disconnected => fault("list reader stopped"),
            mpsc::RecvTimeoutError::Timeout => fault("list command timed out before EOF"),
        })?
    };
    Ok((receive(out)?, receive(err)?))
}

/// Keep the leader unreaped until EOF on both pipes. Its ID still identifies the group
/// if the command exits before a worker closes its copy of stdout or stderr.
pub(crate) fn list_output(
    command: &mut Command,
    deadline: Option<Deadline>,
) -> Result<Listing, HarnessError> {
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
    deadline.check()?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let group = prepare_group(command, deadline.place);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(Listing::StartError(error)),
    };
    let (stdout, stderr) = streams(&mut child, deadline).map_err(|error| {
        let (_, note) = stop_unreaped(&mut child, deadline.start, group);
        match note {
            Some(note) => fault(format!("{error}\n{note}")),
            None => error,
        }
    })?;
    let (run, note) = wait(child, deadline.limit, deadline.start, group);
    if run.timed_out {
        return Err(fault(
            note.as_deref()
                .unwrap_or("list command timed out after EOF"),
        ));
    }
    if let Some(error) = run.fault {
        return Err(fault(error));
    }
    deadline.check()?;
    Ok(Listing::Output(ProgramOutput {
        status: run.output.status,
        stdout,
        stderr,
    }))
}
