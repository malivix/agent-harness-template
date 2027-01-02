//! The only module of `xtask` that writes to stdout or stderr (CODE-41).

mod stdout;

use crate::message::Message;
use std::io::Write;

/// Write a result to stdout or a diagnostic to stderr.
///
/// # Errors
///
/// Returns the error of a failed write.
pub fn show(message: &Message) -> std::io::Result<()> {
    for line in message.lines() {
        match message {
            Message::Diagnostic(_) => error_line(&line)?,
            Message::Data(_) => stdout::line(&line)?,
            Message::Line(_) | Message::Check(_) | Message::Run(_) => {
                stdout::line(&crate::runner_name::rename(&line))?;
            }
        }
    }
    Ok(())
}

/// Writes `question` to stderr and reads one answer line from stdin: true for `y` or `yes`.
///
/// # Errors
///
/// Returns the error of a failed write or read.
pub fn ask(question: &str) -> std::io::Result<bool> {
    error_line(&crate::message::plain(question))?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Writes one line to stderr.
///
/// # Errors
///
/// Returns the error of a failed write.
pub(crate) fn progress(text: &str) -> std::io::Result<()> {
    error_line(&crate::message::plain(text))
}

fn error_line(text: &str) -> std::io::Result<()> {
    let mut err = stderr().lock();
    writeln!(err, "{}", crate::runner_name::rename(text))
}

/// Hold no lock across a read. Both client pipes send diagnostics concurrently.
pub(crate) fn relay_diagnostics(mut pipe: impl std::io::Read) -> std::io::Result<()> {
    std::io::copy(&mut pipe, &mut stderr()).and_then(|_| stderr().flush())
}

fn stderr() -> std::io::Stderr {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    std::io::stderr()
}
