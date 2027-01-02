//! The `harness` runner.

use std::process::ExitCode;

use harness_runner::commands;
use harness_runner::exit::HarnessError;
use harness_runner::message::Message;
use harness_runner::output;
use harness_runner::retired;

/// Runs the command and maps its result onto the exit code. A failed write to stdout or
/// stderr returns the error, so the process ends with code 1. A reader that closes the pipe
/// changes no exit code.
fn main() -> std::io::Result<ExitCode> {
    harness_runner::language::ensure();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // An older install still calls these, and exit 2 of a retired agent hook would block the
    // agent. The line goes to stderr: agents read the stdout of a hook.
    if let Some((line, code)) = retired::command(&args) {
        output::show(&Message::Diagnostic(vec![line]))?;
        return Ok(ExitCode::from(code as u8));
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    match harness_runner::verify::cancellation::supervise(&args) {
        Ok(Some(status)) => return Ok(status),
        Ok(None) => {}
        Err(error) => {
            return fail(&HarnessError::Environment {
                what: format!("cannot supervise verification: {error}"),
                install: "check the runner executable and local socket support".to_owned(),
            });
        }
    }
    name_runner();
    output::start(&args);
    match commands::run(&args) {
        Ok(report) => {
            for message in &report.messages {
                match output::show(message) {
                    // The reader has enough, as `head` has. The result is the same.
                    Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => break,
                    done => done?,
                }
            }
            Ok(ExitCode::from(report.code as u8))
        }
        Err(error) => fail(&error),
    }
}

/// Names the runner in output lines after the current folder.
fn name_runner() {
    if let Ok(here) = std::env::current_dir() {
        harness_runner::runner_name::init_from(&here);
    }
}

fn fail(error: &HarnessError) -> std::io::Result<ExitCode> {
    output::show(&error.message())?;
    Ok(ExitCode::from(error.exit_code() as u8))
}
