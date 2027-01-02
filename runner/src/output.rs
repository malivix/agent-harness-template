//! The only module of `xtask` that writes to stdout or stderr (CODE-41).

mod console;
pub(crate) mod live;
mod stdout;

use crate::message::Message;
use std::io::Write;

/// Set output preferences once, for the command-line executable only.
pub fn start(args: &[String]) {
    console::start(args);
}

pub(crate) fn annotate() -> bool {
    console::CONSOLE.get().is_some_and(|c| c.annotate)
}

fn result_line(line: &str) -> std::io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "terminal detection belongs in output (CODE-41)"
    )]
    let output = std::io::stdout();
    stdout::line(&console::display(line, &output))
}

/// Write a result to stdout or a diagnostic to stderr.
///
/// # Errors
///
/// Returns the error of a failed write.
pub fn show(message: &Message) -> std::io::Result<()> {
    let mut skip = 0;
    if let Message::Run {
        lines,
        annotations,
        sent,
    } = message
    {
        skip = *sent;
        if let Err(error) = console::summary(lines) {
            let _said = error_line(&format!("warning: cannot append the job summary: {error}"));
        }
        for line in annotations {
            stdout::line(line)?;
        }
    }
    for line in message.lines().into_iter().skip(skip) {
        match message {
            Message::Diagnostic(_) => error_line(&line)?,
            Message::Data(_) => stdout::line(&line)?,
            Message::Line(_) | Message::Check(_) | Message::Run { .. } => result_line(&line)?,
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
    writeln!(err, "{}", console::display(text, &stderr()))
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
