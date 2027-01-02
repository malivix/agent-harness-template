//! What people and reviewers said about findings.

mod check_judgment;
mod finding_key;
mod lines;
mod mark;
mod marker;
mod verdict;

pub use check_judgment::CheckJudgment;
pub use finding_key::FindingKey;
pub use mark::Mark;
pub use marker::Marker;
pub use verdict::Verdict;

use std::collections::BTreeMap;
use std::path::Path;

use crate::exit::HarnessError;
use crate::measures::{Level, MeasureId};

const FILE: &str = "marks.jsonl";

/// So many findings of a row must have a mark before the marks count.
const ENOUGH: usize = 20;

/// Adds marks to the ledger at `root`.
///
/// # Errors
///
/// When the ledger cannot be written.
pub fn add(root: &Path, marks: &[Mark]) -> Result<(), HarnessError> {
    lines::add(root, FILE, marks)
}

/// All marks of the ledger at `root`, oldest first.
///
/// # Errors
///
/// When the ledger cannot be read.
pub fn read(root: &Path) -> Result<Vec<Mark>, HarnessError> {
    lines::read(root, FILE)
}

/// The level of `row` after `marks`, oldest first: a medium row whose findings were mostly not
/// useful falls to weak. Marks lift no level, and those of an author do not count.
#[must_use]
pub fn level(row: MeasureId, level: Level, marks: &[Mark]) -> Level {
    if level != Level::Medium {
        return level;
    }
    // One finding counts once. The owner has the last word, and else the last mark counts.
    let mut last: BTreeMap<&FindingKey, (bool, Verdict)> = BTreeMap::new();
    for mark in marks.iter().filter(|mark| mark.row == row.0) {
        let is_owner = match mark.by {
            Marker::Owner => true,
            Marker::Reviewer => false,
            Marker::Author => continue,
        };
        let known = last.entry(&mark.key).or_insert((is_owner, mark.verdict));
        if is_owner || !known.0 {
            *known = (is_owner, mark.verdict);
        }
    }
    let verdicts = last.values().map(|(_, verdict)| *verdict);
    let useful = verdicts.filter(|one| *one == Verdict::Useful).count();
    if last.len() >= ENOUGH && useful * 2 < last.len() {
        Level::Weak
    } else {
        level
    }
}

#[cfg(test)]
mod tests;
