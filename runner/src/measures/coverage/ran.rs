//! The `Ran` type.

use std::collections::BTreeMap;
use std::path::Path;

use crate::adapters::Evidence;
use crate::engine::answer::Reason;
use crate::measures::MeasureId;
use crate::measures::tool_reports::whole_number;
use crate::walk::path_text;

/// What all reports together say about one file.
#[derive(Debug, Default)]
pub(super) struct Seen<'a> {
    /// The lines with code, rising, and whether they ran.
    pub(super) lines: Vec<(u32, bool)>,
    /// The functions that the reports name, by their first line.
    pub(super) functions: BTreeMap<u32, bool>,
    /// The ways out of the decisions, by line and by the name of the way.
    pub(super) branches: BTreeMap<(u32, &'a str), bool>,
}

/// More lines than any file has. An answer with such a number is damaged.
const LINES: u64 = 10_000_000;

/// What ran, by file.
#[derive(Debug)]
pub(super) struct Ran<'a> {
    files: BTreeMap<&'a str, Seen<'a>>,
}

impl<'a> Ran<'a> {
    /// # Errors
    ///
    /// [`Reason::UnknownForm`] for an answer with other words or numbers.
    pub(super) fn new(evidence: &'a Evidence, row: MeasureId) -> Result<Self, Reason> {
        let mut rest = LINES;
        let mut files: BTreeMap<&str, Seen<'_>> = BTreeMap::new();
        for fact in evidence.facts_of(row.0) {
            let (Some(path), Some(line)) = (fact.path.as_deref(), fact.line) else {
                return Err(Reason::UnknownForm);
            };
            let count = whole_number(fact.value).ok_or(Reason::UnknownForm)?;
            let seen = files.entry(path).or_default();
            let ran = count > 0;
            match fact.unit.as_deref() {
                Some("branch") => {
                    let name = fact.name.as_deref().unwrap_or_default();
                    *seen.branches.entry((line, name)).or_default() |= ran;
                }
                Some("function") => *seen.functions.entry(line).or_default() |= ran,
                Some(unit @ ("ran" | "missed")) => {
                    // All files together, so that no answer takes all memory.
                    rest = rest.checked_sub(count).ok_or(Reason::UnknownForm)?;
                    let lines = (line..=u32::MAX).zip(0..count).map(|(own, _)| own);
                    seen.lines.extend(lines.map(|own| (own, unit == "ran")));
                }
                _ => return Err(Reason::UnknownForm),
            }
        }
        for seen in files.values_mut() {
            // A line that several reports know ran when it ran in one of them.
            seen.lines.sort_unstable_by_key(|&(line, ran)| (line, !ran));
            seen.lines.dedup_by_key(|(line, _)| *line);
        }
        Ok(Self { files })
    }

    pub(super) fn of(&self, path: &Path) -> Option<&Seen<'a>> {
        self.files.get(&*path_text(path))
    }
}
