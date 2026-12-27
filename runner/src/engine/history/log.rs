//! Runs `git log` and hands over one commit after the other.
//!
//! A thread for each process writes the names, reads the output and sends what it has read. The
//! caller waits with a limit, so a process that hangs cannot stop the run.

use std::io::{BufReader, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::Instant;

use super::super::answer::Reason;
use super::super::facts::ObjectId;
use super::clock::Clock;
use super::log_reader::{Header, LogReader};
use super::repository::unreadable;
use crate::child::{CLEANUP_LIMIT, poll, stop_child};

/// Commits for which one more process pays: they take Git about 100 ms.
const PER_PROCESS: usize = 100;

/// Commits that may wait for the caller. One with many lines can be large.
const ROOM: usize = 32;

/// Something about a commit with the time of its committer.
pub(super) type Timed<T> = (T, i64);
type Message<T> = Result<Timed<T>, Reason>;

/// Reads what a commit shows after its header.
pub(super) type Parse<T> = fn(&Header, &mut LogReader<BufReader<ChildStdout>>) -> Result<T, Reason>;

/// Reads exactly `commits` with the command that `make` gives, several parts at once. `take` gets
/// them in no order, also those before an error.
pub(super) fn read_commits<T: Send>(
    commits: &[ObjectId],
    make: &dyn Fn() -> Command,
    parse: Parse<T>,
    clock: &Clock<'_>,
    take: &mut dyn FnMut(Timed<T>) -> Result<(), Reason>,
) -> Result<(), Reason> {
    if commits.is_empty() {
        return Ok(());
    }
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let parts = commits.len().div_ceil(PER_PROCESS).min(cores).min(8);
    let inputs = commits.chunks(commits.len().div_ceil(parts)).map(|part| {
        let lines: Vec<String> = part.iter().map(|id| format!("{id}\n")).collect();
        let mut command = make();
        command.arg("--no-walk=unsorted");
        (command, lines.concat())
    });
    run(inputs.collect(), parse, clock, take)
}

/// Reads the commits that `head` has and no one of `bases`, newest first.
pub(super) fn read_range<T: Send>(
    (head, bases): (&ObjectId, &[ObjectId]),
    command: Command,
    parse: Parse<T>,
    clock: &Clock<'_>,
    take: &mut dyn FnMut(Timed<T>) -> Result<(), Reason>,
) -> Result<(), Reason> {
    let bases: Vec<String> = bases.iter().map(|base| format!("^{base}\n")).collect();
    let input = format!("{head}\n{}", bases.concat());
    run(vec![(command, input)], parse, clock, take)
}

fn run<T: Send>(
    inputs: Vec<(Command, String)>,
    parse: Parse<T>,
    clock: &Clock<'_>,
    take: &mut dyn FnMut(Timed<T>) -> Result<(), Reason>,
) -> Result<(), Reason> {
    std::thread::scope(|scope| {
        let (send, receive) = mpsc::sync_channel(ROOM);
        let mut children = Vec::with_capacity(inputs.len());
        let mut done = Ok(());
        for (mut command, input) in inputs {
            let started = start(&mut command).and_then(|(child, writer, reader)| {
                children.push(child);
                let send = send.clone();
                let work = move || serve(writer, &input, reader, parse, &send);
                let thread = std::thread::Builder::new().spawn_scoped(scope, work);
                thread.map(|_| ()).map_err(unreadable)
            });
            if started.is_err() {
                done = started;
                break;
            }
        }
        // The channel ends when the last thread does.
        drop(send);
        let done = done.and_then(|()| receive_all(&receive, clock, take));
        // A thread that waits for room in the channel goes on and ends.
        drop(receive);
        finish(children, done)
    })
}

fn start(command: &mut Command) -> Result<(Child, ChildStdin, ChildStdout), Reason> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unreadable)?;
    match (child.stdin.take(), child.stdout.take()) {
        (Some(writer), Some(reader)) => Ok((child, writer, reader)),
        _ => Err(Reason::Unreadable),
    }
}

/// The work of one thread.
fn serve<T>(
    mut writer: ChildStdin,
    input: &str,
    reader: ChildStdout,
    parse: Parse<T>,
    send: &SyncSender<Message<T>>,
) {
    // Git reads all names before it prints. When it has ended early, its exit tells.
    drop(writer.write_all(input.as_bytes()));
    drop(writer);
    let mut log = LogReader::new(BufReader::with_capacity(1 << 16, reader));
    loop {
        let message = match log.header() {
            Ok(None) => return,
            Ok(Some(header)) => parse(&header, &mut log).map(|fact| (fact, header.committed)),
            Err(reason) => Err(reason),
        };
        let has_failed = message.is_err();
        if send.send(message).is_err() || has_failed {
            return;
        }
    }
}

fn receive_all<T>(
    receive: &Receiver<Message<T>>,
    clock: &Clock<'_>,
    take: &mut dyn FnMut(Timed<T>) -> Result<(), Reason>,
) -> Result<(), Reason> {
    loop {
        match receive.recv_timeout(clock.left()?) {
            Ok(message) => take(message?)?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => return Err(clock.overdue()),
        }
    }
}

/// Ends all processes. Output counts only when its process ended well.
fn finish(children: Vec<Child>, mut done: Result<(), Reason>) -> Result<(), Reason> {
    for mut child in children {
        let status = match done {
            Ok(()) => poll(&mut child, Instant::now(), CLEANUP_LIMIT)
                .ok()
                .flatten(),
            Err(_) => None,
        };
        if status.is_none() {
            drop(stop_child(&mut child));
        }
        if done.is_ok() && !status.is_some_and(|status| status.success()) {
            done = Err(Reason::Unreadable);
        }
    }
    done
}
