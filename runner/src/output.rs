//! The only module of `xtask` that writes to stdout or stderr (CODE-41).

use std::io::Write;

/// Writes one line to stdout.
///
/// # Errors
///
/// Returns the error of a failed write.
pub fn line(text: &str) -> std::io::Result<()> {
    let mut out = stdout().lock();
    writeln!(out, "{}", crate::runner_name::rename(text))
}

/// Writes `question` to stderr and reads one answer line from stdin: true for `y` or `yes`.
///
/// # Errors
///
/// Returns the error of a failed write or read.
pub fn ask(question: &str) -> std::io::Result<bool> {
    error_line(question)?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Writes one line to stderr.
///
/// # Errors
///
/// Returns the error of a failed write.
pub fn error_line(text: &str) -> std::io::Result<()> {
    let mut err = stderr().lock();
    writeln!(err, "{}", crate::runner_name::rename(text))
}

fn stdout() -> std::io::Stdout {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    std::io::stdout()
}

fn stderr() -> std::io::Stderr {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    std::io::stderr()
}

pub(crate) enum Relay {
    Stdout,
    Stderr,
}

impl Relay {
    pub(crate) fn copy(self, mut pipe: impl std::io::Read) -> std::io::Result<()> {
        match self {
            Self::Stdout => std::io::copy(&mut pipe, &mut stdout()).and_then(|_| stdout().flush()),
            Self::Stderr => std::io::copy(&mut pipe, &mut stderr()).and_then(|_| stderr().flush()),
        }
    }
}
