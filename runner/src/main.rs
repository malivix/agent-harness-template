//! The `harness` runner.

use std::process::ExitCode;

use harness_runner::exit::HarnessError;
use harness_runner::output;
use harness_runner::{commands, hook};

/// Runs the command and maps its result onto the exit code. A failed write to stdout or
/// stderr returns the error, so the process ends with code 1.
fn main() -> std::io::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Ok(here) = std::env::current_dir() {
        harness_runner::runner_name::init_from(&here);
    }
    if let Some((name, rest)) = args.split_first()
        && name == "hook"
    {
        return run_hook(rest);
    }
    match commands::run(&args) {
        Ok(report) => {
            for line in &report.lines {
                output::line(line)?;
            }
            Ok(ExitCode::from(report.code as u8))
        }
        Err(error) => fail(&error),
    }
}

/// Runs `cargo xtask hook`, which picks its own streams and exit code (harness.md section
/// 5.2).
fn run_hook(args: &[String]) -> std::io::Result<ExitCode> {
    let reply = hook::run(args);
    for line in &reply.out {
        output::line(line)?;
    }
    for line in &reply.err {
        output::error_line(line)?;
    }
    Ok(ExitCode::from(reply.exit))
}

fn fail(error: &HarnessError) -> std::io::Result<ExitCode> {
    output::error_line(&error.to_string())?;
    Ok(ExitCode::from(error.exit_code() as u8))
}
