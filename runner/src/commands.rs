//! Parses the command line by hand and runs the command it names.

mod adapter;
mod blocked;
mod check_harness;
pub mod doctor;
mod help;
pub mod init;
mod ledger_cmd;
mod stats;
pub mod sync;
mod tool_probe;
pub mod tools_install;
pub mod upgrade;
pub mod verify;
pub(crate) mod workon;
mod workspace_cmd;

pub(crate) use check_harness::problem_line;

use crate::exit::{ExitCode, HarnessError};

const BUILD: &str = env!("HARNESS_BUILD_REVISION");

fn version() -> String {
    format!(
        "harness {} (build revision {BUILD})",
        env!("CARGO_PKG_VERSION")
    )
}

/// Compare the build HEAD with the commit used for the render. Never infer a pin from a tag.
pub(crate) fn revision_hint(pin: &str) -> Option<String> {
    if BUILD == pin {
        return None;
    }
    let status = if BUILD == "unknown" {
        "runner build revision unknown".to_owned()
    } else {
        format!("runner build revision {BUILD} differs from the pin")
    };
    Some(format!(
        "{status}. Install runner {pin} and check again before running harness sync"
    ))
}

/// What a command prints on stdout and how it ends.
#[derive(Debug)]
pub struct Report {
    /// What to show, in order.
    pub messages: Vec<crate::message::Message>,
    /// The exit code.
    pub code: ExitCode,
}

impl Report {
    /// Keep a final path usable by scripts even if it includes tabs or the
    /// project command name. A line break must not create another answer.
    fn with_path(mut self, path: &std::path::Path) -> Self {
        let name = path.to_string_lossy();
        let line = if name.chars().any(|c| c.is_control() && c != '\t') {
            crate::message::plain(&name)
        } else {
            name.into_owned()
        };
        self.messages.push(crate::message::Message::Data(line));
        self
    }

    fn text(lines: Vec<String>, code: ExitCode) -> Self {
        Self {
            messages: lines
                .into_iter()
                .map(crate::message::Message::Line)
                .collect(),
            code,
        }
    }

    /// Render a result without writing to the terminal.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.messages
            .iter()
            .flat_map(crate::message::Message::lines)
            .collect()
    }
}

/// Runs the command named by the first argument.
///
/// # Errors
///
/// Returns a [`HarnessError`] for a bad command line, a bad config or a missing tool.
pub fn run(args: &[String]) -> Result<Report, HarnessError> {
    match args.split_first() {
        Some((name, [])) if matches!(name.as_str(), "help" | "--help" | "-h") => help::page(None),
        Some((name, [command]))
            if name == "help" && !matches!(command.as_str(), "--help" | "-h") =>
        {
            help::page(Some(command))
        }
        Some((name, [])) if matches!(name.as_str(), "version" | "--version") => {
            Ok(Report::text(vec![version()], ExitCode::Success))
        }
        Some((name, [flag])) if matches!(flag.as_str(), "--help" | "-h") => help::page(Some(name)),
        Some((name, rest)) if name == "check-harness" => check_harness::run_harness(rest),
        Some((name, rest)) if name == "check" => check_harness::run_check(rest),
        Some((name, rest)) if name == "doctor" => doctor::run(rest),
        Some((name, rest)) if name == "tools" => tools_install::run(rest),
        Some((name, rest)) if name == "verify" => verify::run(rest),
        Some((name, rest)) if name == "workon" => workon::run(rest),
        Some((name, rest)) if name == "blocked" => blocked::run(rest),
        Some((name, rest)) if name == "workspace" => workspace_cmd::run(rest),
        Some((name, rest)) if name == "stats" => stats::run(rest),
        Some((name, rest)) if name == "sync" => sync::run(rest),
        Some((name, rest)) if name == "init" => init::run(rest),
        Some((name, rest)) if name == "upgrade" => upgrade::run(rest),
        Some((name, rest)) if name == "adapter" => adapter::run(rest),
        Some((name, _)) => Err(help::unknown(name)),
        None => Err(HarnessError::Usage(crate::message::wrong_command(
            "a command is required",
            &["see all commands: `cargo xtask --help`".to_owned()],
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn each_command_prints_its_usage_for_help() {
        let verify = run(&args(&["verify", "--help"])).unwrap();
        assert_eq!(verify.code, ExitCode::Success);
        assert!(
            verify
                .lines()
                .iter()
                .any(|line| line.starts_with("Usage: cargo xtask verify [<check>...]"))
        );
        let doctor = run(&args(&["doctor", "-h"])).unwrap();
        assert!(doctor.lines().iter().any(|line| line.contains("--quiet")));
        let check = run(&args(&["check", "--help"])).unwrap();
        assert!(
            check
                .lines()
                .iter()
                .any(|line| line == "Usage: cargo xtask check <check>")
        );
        run(&args(&["nope", "--help"])).unwrap_err();
    }
}
