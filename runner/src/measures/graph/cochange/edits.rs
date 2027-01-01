//! One bit per commit per edited module. Lookups intersect two short bitmaps
//! instead of constructing all pairs in large commits.
use super::Side;
use crate::engine::answer::Reason;
use crate::engine::facts::ChangeStatus;
use crate::engine::{CommitKind, History, Work};
use crate::measures::{View, changed};
use std::collections::HashMap;
use std::path::Path;

#[cfg(test)]
mod tests;

pub(super) struct Edits {
    bits: Vec<Vec<u64>>,
}

impl Edits {
    fn record(&mut self, module: u32, index: usize, work: &Work) -> Result<(), Reason> {
        let row = &mut self.bits[module as usize];
        let word = index / 64;
        if row.len() <= word {
            work.draw((word + 1 - row.len()) as u64)?;
            row.resize(word + 1, 0);
        }
        row[word] |= 1_u64 << (index % 64);
        Ok(())
    }

    pub(super) fn together(&self, a: u32, b: u32, work: &Work) -> Result<bool, Reason> {
        let left = &self.bits[a as usize];
        let right = &self.bits[b as usize];
        work.draw(1 + left.len().min(right.len()) as u64)?;
        let mut n = 0;
        for (x, y) in left.iter().zip(right) {
            n += (x & y).count_ones();
            if n >= 3 {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(super) fn index(side: &Side<'_>, view: &View<'_>) -> Result<Edits, Reason> {
    let year = view.year()?;
    let work = view.work();
    work.draw(1 + view.sources().change.files.len() as u64)?;
    let mut names = HashMap::new();
    for file in side.records() {
        if let Some(module) = side.module(file.file) {
            let path = &view
                .head()
                .sources()
                .file(file.file)
                .ok_or(Reason::PartUnread)?
                .path;
            names.insert(path.as_ref(), module);
        }
    }
    // A worktree move has no commit yet. A copy must not inherit the original.
    for (old, now) in changed::moves(view.sources()) {
        if let Some(&module) = names.get(now.as_ref()) {
            names.entry(old).or_insert(module);
        }
    }
    collect(year, names, side.count(), work)
}

fn collect<'a>(
    year: &'a History,
    mut names: HashMap<&'a Path, u32>,
    modules: u32,
    work: &Work,
) -> Result<Edits, Reason> {
    year.is_whole()?;
    if !year.has_lines() {
        return Err(Reason::PartialClone);
    }
    let mut edits = Edits {
        bits: vec![Vec::new(); modules as usize],
    };
    let mut index = 0;
    for commit in &year.commits {
        work.draw(1 + commit.files.len() as u64)?;
        if commit.kind == CommitKind::Merge {
            continue;
        }
        // Apply moves together after reading all the paths. The old name can
        // itself be the destination of another move in this commit.
        let mut moved = Vec::new();
        for file in &commit.files {
            let path = file.path.as_path();
            if file.status == ChangeStatus::Deleted {
                names.remove(path);
                continue;
            }
            let Some(&module) = names.get(path) else {
                continue;
            };
            if file.status == ChangeStatus::Renamed {
                let old = file.old_path.as_deref().ok_or(Reason::UnclearLink)?;
                moved.push((path, old, module));
            }
            let lines = file.lines.ok_or(Reason::PartialClone)?;
            if lines != (0, 0) {
                edits.record(module, index, work)?;
            }
            // Walk backwards only as far as the birth of this file.
            // A prior occupant of this path has a different history.
            if matches!(file.status, ChangeStatus::Added | ChangeStatus::Copied) {
                names.remove(path);
            }
        }
        for &(path, _, _) in &moved {
            names.remove(path);
        }
        for (_, old, module) in moved {
            if names.insert(old, module).is_some_and(|id| id != module) {
                return Err(Reason::UnclearLink);
            }
        }
        index += 1;
    }
    if index < 50 {
        return Err(Reason::TooFewValues);
    }
    Ok(edits)
}
