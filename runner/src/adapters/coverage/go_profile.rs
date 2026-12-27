//! The profile of `go test -coverprofile`: `mode: <mode>`, then one line for each block of
//! statements: `<file>:<line>.<column>,<line>.<column> <statements> <count>`.

use std::collections::BTreeMap;

use super::ran_lines::{RanLines, has_run, line_number};
use super::report_root::ReportRoot;
use crate::engine::answer::Reason;

/// The most lines of one block. A longer one is damage, and it would take long to fill in.
const BLOCK: u32 = 100_000;

/// The files of the project in the profile.
///
/// # Errors
///
/// [`Reason::ReportCut`] when a line is not whole or when there is no block at all. A profile that
/// was cut between two lines does not show it; the unit then finds functions without a line.
pub(super) fn read(text: &str, place: &ReportRoot) -> Result<Vec<RanLines>, Reason> {
    if !text.ends_with('\n') {
        return Err(Reason::ReportCut);
    }
    let mut files: BTreeMap<&str, Option<RanLines>> = BTreeMap::new();
    for line in text.lines().filter(|line| !line.starts_with("mode:")) {
        let (written, block) = line.rsplit_once(':').ok_or(Reason::ReportCut)?;
        let mut parts = block.split([',', ' ']);
        let mut next = || parts.next().ok_or(Reason::ReportCut);
        let (first, last, statements) = (next()?, next()?, next()?);
        let ran = has_run(next()?)?;
        let row = |at: &str| {
            let (row, _) = at.split_once('.').ok_or(Reason::ReportCut)?;
            line_number(row)
        };
        let (first, last) = (row(first)?, row(last)?);
        if last < first || last - first > BLOCK {
            return Err(Reason::ReportCut);
        }
        // An empty block has nothing that could run.
        if !has_run(statements)? {
            continue;
        }
        let file = files.entry(written).or_insert_with(|| {
            let path = place.path_in_module(written)?;
            Some(RanLines {
                path,
                ..RanLines::default()
            })
        });
        if let Some(file) = file {
            // The line of an `if` ends the block before it and starts the one inside.
            for own in first..=last {
                *file.line(own) |= ran;
            }
        }
    }
    if files.is_empty() {
        return Err(Reason::ReportCut);
    }
    Ok(files.into_values().flatten().collect())
}
