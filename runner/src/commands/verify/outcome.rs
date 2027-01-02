//! The `Outcome` type of the `verify` module, in its own file (CODE-13).

use crate::commands::Report;
use crate::exit::ExitCode;
use crate::message::RunText;

/// How the run of one checkout ended.
#[derive(Debug)]
pub(super) struct Outcome {
    /// What it says.
    pub(super) text: RunText,
    pub(super) code: ExitCode,
}

impl Outcome {
    pub(super) fn report(&self) -> Report {
        Report {
            messages: vec![crate::message::Message::Run(self.text.lines())],
            code: self.code,
        }
    }
}
