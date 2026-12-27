//! Which lines a change replaced by which.

use std::ops::Range;

use crate::engine::answer::LineRange;
use crate::engine::facts::ChangedFile;

/// Lines of the old text and those that stand there now. One of the two can be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) old: Range<u32>,
    pub(super) new: Range<u32>,
}

/// Those of a file that change a line of `lines` or put something between two of them.
pub(super) fn within(edits: &[Edit], lines: LineRange) -> &[Edit] {
    let start = edits.partition_point(|edit| edit.old.end <= lines.first);
    let end = edits.partition_point(|edit| edit.old.start <= lines.last);
    &edits[start..end.max(start)]
}

/// The edits of a file, from its first line on.
pub(super) fn edits(file: &ChangedFile) -> Vec<Edit> {
    let (removed, added) = (joined(&file.removed), joined(&file.added));
    let mut removed = removed.into_iter().peekable();
    let mut added = added.into_iter().peekable();
    let mut found = Vec::new();
    // The line after the last edit, before and now. In between both sides have the same lines.
    let (mut old_end, mut new_end) = (1_u32, 1_u32);
    loop {
        let old = removed.peek().map(|own| own.start.saturating_sub(old_end));
        let new = added.peek().map(|own| own.start.saturating_sub(new_end));
        let Some(same) = old.into_iter().chain(new).min() else {
            return found;
        };
        let (old_start, new_start) = (old_end + same, new_end + same);
        let old = removed.next_if(|_| old == Some(same));
        let new = added.next_if(|_| new == Some(same));
        let edit = Edit {
            old: old.unwrap_or(old_start..old_start),
            new: new.unwrap_or(new_start..new_start),
        };
        (old_end, new_end) = (edit.old.end, edit.new.end);
        found.push(edit);
    }
}

/// The line where an old line that no edit touches stands now.
pub(super) fn line_now(edits: &[Edit], line: u32) -> u32 {
    let before = edits.partition_point(|edit| edit.old.end <= line);
    let last = before.checked_sub(1).and_then(|at| edits.get(at));
    last.map_or(line, |edit| edit.new.end + (line - edit.old.end))
}

/// Ranges that follow each other without a line between them become one.
fn joined(ranges: &[LineRange]) -> Vec<Range<u32>> {
    let mut found: Vec<Range<u32>> = Vec::new();
    for range in ranges {
        let end = range.last.saturating_add(1);
        match found.last_mut().filter(|last| last.end >= range.first) {
            Some(last) => last.end = last.end.max(end),
            None => found.push(range.first..end),
        }
    }
    found
}
