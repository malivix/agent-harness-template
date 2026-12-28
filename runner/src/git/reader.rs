//! One Git process that answers many small questions of a run, so that not each of them starts Git.
//!
//! It reads a name such as `HEAD` anew for each question, as a new process does, and it keeps no
//! answer. What it cannot answer, a new Git answers: an older Git without `--batch-command`, a
//! folder that is no repository, and each fault. So it changes no result and no error text.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{Index, command, is_object_id};

/// The reader of the checkout that a run works in.
static READER: Mutex<Option<Reader>> = Mutex::new(None);

struct Reader {
    root: PathBuf,
    /// `None` before the first question.
    process: Option<Process>,
}

struct Process {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

/// What Git says about one name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// It names no object here.
    Missing,
    /// The ID of the object that it names, and its text where that was asked for.
    Object { id: String, text: Vec<u8> },
}

impl Answer {
    pub(super) fn id(&self) -> Option<&str> {
        match self {
            Self::Missing => None,
            Self::Object { id, .. } => Some(id),
        }
    }
}

/// Keeps one Git for the questions about the checkout at `root`, until [`stop`]. It starts with the
/// first question.
pub(crate) fn serve(root: &Path) {
    *reader() = Some(Reader {
        root: root.to_owned(),
        process: None,
    });
}

/// Ends the process of [`serve`]. Later questions start Git again.
pub(crate) fn stop() {
    reader().take();
}

/// Ends the Git behind the reader, as a crash does.
#[cfg(test)]
pub(super) fn kill() {
    let mut kept = reader();
    let process = kept.as_mut().and_then(|own| own.process.as_mut());
    if let Some(process) = process {
        process.child.kill().unwrap();
    }
}

fn reader() -> MutexGuard<'static, Option<Reader>> {
    READER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The commit that each of `names` is, or `None` when a new Git has to answer.
pub(super) fn ids(root: &Path, names: &[String]) -> Option<Vec<Answer>> {
    ask(root, names, "info")
}

/// The text of the file `name`, or `None` when a new Git has to answer.
pub(super) fn file(root: &Path, name: String) -> Option<Answer> {
    ask(root, &[name], "contents")?.pop()
}

fn ask(root: &Path, names: &[String], what: &str) -> Option<Vec<Answer>> {
    // The questions are lines.
    if names.iter().any(|name| name.contains(char::is_control)) {
        return None;
    }
    let mut kept = reader();
    let own = kept.as_mut().filter(|own| own.root == root)?;
    if own.process.is_none() {
        own.process = Process::start(root);
    }
    let process = own.process.as_mut();
    let answers = process.and_then(|process| process.ask(names, what));
    if answers.is_none() {
        // What is left in the pipe belongs to no later question.
        kept.take();
    }
    answers
}

impl Process {
    fn start(root: &Path) -> Option<Self> {
        let mut child = command(root, Index::Drop)
            .args(["cat-file", "--batch-command"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (input, output) = (child.stdin.take()?, child.stdout.take()?);
        Some(Self {
            child,
            input,
            output: BufReader::new(output),
        })
    }

    fn ask(&mut self, names: &[String], what: &str) -> Option<Vec<Answer>> {
        let lines: Vec<String> = names
            .iter()
            .map(|name| format!("{what} {name}\n"))
            .collect();
        self.input.write_all(lines.concat().as_bytes()).ok()?;
        let answer = |name: &String| self.answer(name, what);
        names.iter().map(answer).collect()
    }

    fn answer(&mut self, name: &str, what: &str) -> Option<Answer> {
        let with_text = what == "contents";
        let mut line = String::new();
        self.output.read_line(&mut line).ok()?;
        let line = line.strip_suffix('\n')?;
        if line.strip_suffix(" missing") == Some(name) {
            return Some(Answer::Missing);
        }
        let mut parts = line.split(' ');
        let (id, kind) = (parts.next()?, parts.next()?);
        let size: usize = parts.next()?.parse().ok()?;
        let is_whole = is_object_id(id) && parts.next().is_none();
        if !is_whole || (with_text && kind != "blob") {
            return None;
        }
        let mut text = Vec::new();
        if with_text {
            // The text ends with a line break of its own.
            let size = u64::try_from(size).ok()?.checked_add(1)?;
            let read = (&mut self.output).take(size).read_to_end(&mut text).ok()?;
            if read as u64 != size || text.pop() != Some(b'\n') {
                return None;
            }
        }
        Some(Answer::Object {
            id: id.to_owned(),
            text,
        })
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // It only reads, so nothing is lost.
        let _gone = self.child.kill();
        let _status = self.child.wait();
    }
}
