//! Keep the process handle outside the pipe worker so a blocked read cannot prevent cleanup.

use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use super::{fault, io_fault};
use crate::child::{CLEANUP_LIMIT, poll, stop_child};
use crate::exit::HarnessError;

/// Maximum time for one Git response. This includes a possible object fetch.
pub(super) const RESPONSE: Duration = Duration::from_secs(60);

/// One writer and one reader. A Git result is valid only after EOF and a successful exit.
#[derive(Debug)]
pub(super) struct Process<T> {
    child: Child,
    result: Receiver<Result<T, HarnessError>>,
}

impl<T: Send + 'static> Process<T> {
    pub(super) fn start(
        command: &mut Command,
        work: impl FnOnce(ChildStdin, ChildStdout) -> Result<T, HarnessError> + Send + 'static,
    ) -> Result<Self, HarnessError> {
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| io_fault(&error))?;
        let (send, result) = mpsc::sync_channel(1);
        let mut process = Self { child, result };
        let Some(input) = process.child.stdin.take() else {
            return Err(fault("missing input pipe"));
        };
        let Some(output) = process.child.stdout.take() else {
            return Err(fault("missing output pipe"));
        };
        std::thread::Builder::new()
            .spawn(move || {
                drop(send.try_send(work(input, output)));
            })
            .map_err(|error| io_fault(&error))?;
        Ok(process)
    }

    pub(super) fn finish(mut self, limit: Duration) -> Result<T, HarnessError> {
        let result = receive(&self.result, limit)?;
        let status = poll(&mut self.child, Instant::now(), CLEANUP_LIMIT)
            .map_err(|error| io_fault(&error))?
            .ok_or_else(|| fault("timed out waiting for Git to exit"))?;
        if !status.success() {
            return Err(fault(&format!("Git returned `{status}`")));
        }
        Ok(result)
    }
}

pub(super) fn receive<T>(
    result: &Receiver<Result<T, HarnessError>>,
    limit: Duration,
) -> Result<T, HarnessError> {
    result.recv_timeout(limit).map_err(|error| match error {
        mpsc::RecvTimeoutError::Timeout => fault("Git response timed out"),
        mpsc::RecvTimeoutError::Disconnected => fault("Git pipe worker stopped"),
    })?
}

impl<T> Drop for Process<T> {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            drop(stop_child(&mut self.child));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{Index, command};
    use std::io::{BufReader, Read};
    use std::path::Path;

    #[test]
    fn reject_a_failed_exit_after_a_complete_response() {
        let git = &mut command(Path::new("."), Index::Drop);
        let process = Process::start(git.arg("--no-such-option"), |input, output| {
            drop(input);
            super::super::expect_end(&mut BufReader::new(output))
        })
        .unwrap();
        let error = process.finish(RESPONSE).unwrap_err();
        assert!(error.to_string().contains("Git returned"), "{error}");
    }

    #[test]
    fn reject_unsolicited_pipe_data() {
        let git = &mut command(Path::new("."), Index::Drop);
        let process = Process::start(git.arg("--version"), |input, output| {
            drop(input);
            let mut reader = BufReader::new(output);
            let mut first = [0];
            reader
                .read_exact(&mut first)
                .map_err(|error| io_fault(&error))?;
            super::super::expect_end(&mut reader)
        })
        .unwrap();
        let error = process.finish(RESPONSE).unwrap_err();
        assert!(error.to_string().contains("extra bytes"), "{error}");
    }

    #[test]
    fn pipe_timeout_stops_a_child_waiting_for_input() {
        let git = &mut command(Path::new("."), Index::Drop);
        let (closed, observed) = mpsc::sync_channel(1);
        let process = Process::start(
            git.args(["hash-object", "--stdin"]),
            move |input, output| {
                // With stdin open, neither side can make progress until the caller stops Git.
                super::super::expect_end(&mut BufReader::new(output))?;
                // Observe EOF while this worker still holds the child's input open.
                closed.try_send(()).unwrap();
                drop(input);
                Ok(())
            },
        )
        .unwrap();
        let error = process.finish(Duration::from_millis(50)).unwrap_err();
        assert!(
            error.to_string().contains("Git response timed out"),
            "{error}"
        );
        assert!(
            observed.recv_timeout(CLEANUP_LIMIT).is_ok(),
            "Git still holds its output"
        );
    }
}
