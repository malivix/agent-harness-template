//! The parser `facts`: the answer of an adapter becomes the result of its step.

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;

/// Reads the answer that the program wrote.
///
/// # Errors
///
/// While it is not built. A step cannot name this parser before.
pub fn parse(
    _output: &ProgramOutput,
    _context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    Err(HarnessError::not_built("the parser `facts`"))
}
