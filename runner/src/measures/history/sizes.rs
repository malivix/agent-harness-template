//! The size of the change against the earlier ones of the project.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::engine::answer::{LineRange, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{ObjectId, PathClass};
use crate::engine::{CommitFacts, History, class_of_path};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("change-size");

/// The product lines that the change adds and takes away, with those of each change of 12 months.
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let change = view.change()?;
    let bases = change.bases.as_ref().map_err(|reason| *reason)?;
    let year = view.year()?;
    if !year.has_lines() {
        return Err(Reason::PartialClone);
    }
    let sources = view.sources().files.iter();
    let classes: HashMap<&Path, PathClass> =
        sources.map(|file| (&*file.path, file.class)).collect();
    let files = change.files.iter();
    let product = files.filter(|file| classes.get(&*file.path) == Some(&PathClass::Product));
    let ranges = product.flat_map(|file| file.added.iter().chain(&file.removed));
    let size: u64 = ranges.copied().map(length).sum();
    out.looked(ROW, change.files.len() as u64);
    if change.files.is_empty() {
        return Ok(());
    }
    let start = bases.first().and_then(|base| ObjectId::parse(base));
    let before = start.map_or_else(Vec::new, |start| earlier(year, start));
    out.population(ROW, before);
    let value = Sides::head(Value::count(size));
    out.value(ROW, Place::project(), value, Rests::OnPlace);
    Ok(())
}

fn length(lines: LineRange) -> u64 {
    u64::from(lines.last.saturating_sub(lines.first)) + 1
}

/// The product lines of each change on the first line of parents from `start` back. A merge brings the
/// commits of its branch, so it counts with their lines. One whose branch began before the year
/// is left out: nobody knows its size.
pub(super) fn earlier(year: &History, start: ObjectId) -> Vec<f64> {
    let known: HashMap<ObjectId, &CommitFacts> = year
        .commits
        .iter()
        .map(|commit| (commit.id, commit))
        .collect();
    let mut line = Vec::new();
    let mut next = Some(start);
    while let Some(commit) = next.and_then(|id| known.get(&id)) {
        line.push(*commit);
        next = commit.parents.first().copied();
    }
    // From the oldest on, so that a commit belongs to the change that brought it in first.
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut sizes = Vec::new();
    for commit in line.into_iter().rev() {
        seen.insert(commit.id);
        let mut lines = lines_of(commit);
        let mut is_whole = true;
        let mut open: Vec<ObjectId> = commit.parents.iter().skip(1).copied().collect();
        while let Some(id) = open.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Some(own) = known.get(&id) {
                lines += lines_of(own);
                open.extend(&own.parents);
            } else {
                is_whole = false;
            }
        }
        if is_whole {
            sizes.push(f64::from(u32::try_from(lines).unwrap_or(u32::MAX)));
        }
    }
    sizes
}

fn lines_of(commit: &CommitFacts) -> u64 {
    let files = commit.files.iter();
    let product = files.filter(|file| class_of_path(&file.path) == PathClass::Product);
    // A picture has no lines.
    let lines = product.filter_map(|file| file.lines);
    lines
        .map(|(added, removed)| u64::from(added) + u64::from(removed))
        .sum()
}
