//! The only module of `xtask` that writes to stdout or stderr (CODE-41).

use std::io::Write;

/// Writes one line to stdout.
///
/// # Errors
///
/// Returns the error of a failed write.
pub fn line(text: &str) -> std::io::Result<()> {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    let mut out = std::io::stdout().lock();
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
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the one output module of xtask (CODE-41)"
    )]
    let mut err = std::io::stderr().lock();
    writeln!(err, "{}", crate::runner_name::rename(text))
}
