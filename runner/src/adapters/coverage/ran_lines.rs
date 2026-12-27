//! The `RanLines` type.

use std::collections::BTreeMap;

use crate::engine::answer::Reason;

/// What a report says about one file.
///
/// It holds whether something ran and not how often: that is all that a row asks, and tools count
/// in different ways.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RanLines {
    /// The path below the root of the project.
    pub(super) path: String,
    /// The lines with code.
    pub(super) lines: BTreeMap<u32, bool>,
    /// The functions, by their first line. A function on one line needs it: the line runs when the
    /// function is made.
    pub(super) functions: BTreeMap<u32, bool>,
    /// The outcomes of decisions, by line and by the name that the tool gives to the outcome.
    pub(super) branches: BTreeMap<(u32, String), bool>,
}

impl RanLines {
    /// Whether a line ran. With several words about it, it ran when any of them says so.
    pub(super) fn line(&mut self, line: u32) -> &mut bool {
        self.lines.entry(line).or_default()
    }
}

/// The largest number of a line. A larger one is damage.
const LINES: u32 = 10_000_000;

/// A number of a line. Tools write 0 for code that stands nowhere.
pub(super) fn line_number(text: &str) -> Result<u32, Reason> {
    let line = text.parse().map_err(|_error| Reason::ReportCut)?;
    if line > LINES {
        return Err(Reason::ReportCut);
    }
    Ok(line)
}

/// Whether a count is above 0. Some tools write more digits than an integer holds.
pub(super) fn has_run(count: &str) -> Result<bool, Reason> {
    // An old fault of a tool writes a count below 0. Nobody knows what it means.
    if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Reason::ReportCut);
    }
    Ok(count.bytes().any(|byte| byte != b'0'))
}
