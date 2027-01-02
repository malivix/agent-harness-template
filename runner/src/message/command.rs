//! What a command hands to the writer.

use super::{Block, plain, shape::Shape};

/// Keep text from an argument from starting a command in the CI log.
fn line_of(text: &str) -> String {
    let line = plain(text);
    if line.starts_with("::") {
        return format!("  | {line}");
    }
    line
}

/// A command result, a machine-readable answer or a diagnostic.
#[derive(Debug)]
pub enum Message {
    /// One human-readable line. A file name cannot start a second one.
    Line(String),
    /// A check with its problems, places and actions.
    Check(Box<Block>),
    /// A verification already laid out to the run budget.
    Run(Vec<String>),
    /// A protocol payload. Do not rewrite tool names or whitespace.
    Data(String),
    /// A command that could not start or has been retired.
    Diagnostic(Vec<String>),
}

impl Message {
    /// Render each part once before writing it to its stream.
    pub(crate) fn lines(&self) -> Vec<String> {
        match self {
            Self::Line(line) => vec![line_of(line)],
            Self::Data(data) => vec![data.clone()],
            Self::Diagnostic(lines) => lines.iter().map(|line| line_of(line)).collect(),
            Self::Run(lines) => lines.clone(),
            Self::Check(block) => block.lines(Shape::Full),
        }
    }

    /// Write one message from a helper program.
    ///
    /// # Errors
    ///
    /// Returns the error of a failed write.
    pub fn show(&self) -> std::io::Result<()> {
        crate::output::show(self)
    }
}
