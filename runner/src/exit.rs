//! Exit codes and the error type that maps onto them.

use std::path::PathBuf;

use crate::message::Unmet;

mod exit_code;
pub use exit_code::ExitCode;

/// An error that stops the harness before or outside a check.
#[derive(Debug)]
pub enum HarnessError {
    /// The command line is wrong. The text says how.
    Usage(String),
    /// A harness config file is missing or invalid.
    Config {
        /// The config file.
        path: PathBuf,
        /// The line of the fault, when known.
        line: Option<u32>,
        /// What is wrong.
        message: String,
    },
    /// An existing proposal must be reviewed before another copy can be created.
    PendingCopy(String),
    /// A required tool or setting is missing.
    Environment {
        /// What is missing.
        what: String,
        /// The command or step that fixes it.
        install: String,
    },
    /// The tools of these checks are missing. There is at least one.
    Unmet(Vec<Unmet>),
}

impl std::fmt::Display for HarnessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(text) => f.write_str(text),
            Self::Config {
                path,
                line,
                message,
            } => match line {
                Some(line) => write!(f, "{}:{line}: {message}", path.display()),
                None => write!(f, "{}: {message}", path.display()),
            },
            Self::PendingCopy(path) => write!(
                f,
                "pending-copy: kept `{path}`\nhelp: review the copy and move it aside before retrying"
            ),
            Self::Environment { what, install } => write!(f, "{what}; fix: {install}"),
            Self::Unmet(checks) => {
                for (at, one) in checks.iter().enumerate() {
                    let start = if at == 0 { "" } else { "\n" };
                    write!(
                        f,
                        "{start}step {}: {} in {}; ",
                        one.check, one.fact, one.place
                    )?;
                    write!(f, "fix: {}", one.help)?;
                }
                Ok(())
            }
        }
    }
}

impl HarnessError {
    /// A part of the runner that is planned and not built. It is never taken for a result.
    #[must_use]
    pub fn not_built(part: &str) -> Self {
        Self::Environment {
            what: format!("{part} is not built yet"),
            install: "use a later version of harness".to_owned(),
        }
    }

    /// The exit code this error ends the process with.
    #[must_use]
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Usage(_) => ExitCode::Usage,
            Self::Config { .. } => ExitCode::Config,
            Self::PendingCopy(_) | Self::Environment { .. } | Self::Unmet(_) => {
                ExitCode::Environment
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_match_the_table() {
        assert_eq!(ExitCode::Success as u8, 0);
        assert_eq!(ExitCode::Failed as u8, 1);
        assert_eq!(ExitCode::Usage as u8, 2);
        assert_eq!(ExitCode::Config as u8, 3);
        assert_eq!(ExitCode::Environment as u8, 4);
        assert_eq!(
            HarnessError::Usage(String::new()).exit_code(),
            ExitCode::Usage
        );
        let config = HarnessError::Config {
            path: std::path::PathBuf::new(),
            line: None,
            message: String::new(),
        };
        assert_eq!(config.exit_code(), ExitCode::Config);
        let environment = HarnessError::Environment {
            what: String::new(),
            install: String::new(),
        };
        assert_eq!(environment.exit_code(), ExitCode::Environment);
    }
}
