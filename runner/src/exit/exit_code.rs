//! The `ExitCode` type of the `exit` module, in its own file (CODE-13).

/// The process exit codes of the harness, from harness.md section 4.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    /// Every step passed.
    Success = 0,
    /// A step failed, or its state is `UNKNOWN`.
    Failed = 1,
    /// The command line is wrong.
    Usage = 2,
    /// A harness config file is missing or invalid.
    Config = 3,
    /// A required tool or setting is missing from the environment.
    Environment = 4,
}
