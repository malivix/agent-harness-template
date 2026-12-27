//! The `ProgramOutput` type of the `checks` module, in its own file (CODE-13).

/// What a program step printed, for its parser.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProgramOutput {
    /// The exit status, or `None` when a signal ended the program.
    pub status: Option<i32>,
    /// The signal that ended the program, when one did and the system names it.
    pub signal: Option<i32>,
    /// Everything the program wrote to stdout.
    pub stdout: Vec<u8>,
    /// Everything the program wrote to stderr.
    pub stderr: Vec<u8>,
}
