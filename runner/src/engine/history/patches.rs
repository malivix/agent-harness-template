//! Transient hunks of edits. No source text goes into the store.

use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::{Path, PathBuf};

use super::super::answer::Reason;
use super::super::facts::{ObjectId, PathClass, SourceLanguage, SourceSet};
use super::line_reader::{self, Changes, Edit};
use super::log_reader::{Header, LogReader};
use super::{Clock, CommitLines, History, Repository, Work, fact::Fact as _, log};

/// A commit's hunks, each with a path, removed text and added text.
pub type Patch = Vec<(PathBuf, String, String)>;

#[derive(Default)]
struct Hunks {
    path: Option<PathBuf>,
    sides: Vec<(String, String)>,
}

fn source(path: &Path) -> bool {
    SourceLanguage::of(path).is_some() && crate::engine::class_of_path(path) == PathClass::Product
}

impl Changes for Hunks {
    type Cost = usize;

    fn begin(&mut self, path: &Path) {
        if self.path.is_none() && source(path) {
            self.path = Some(path.to_owned());
        }
        if self.path.is_some() {
            self.sides.push((String::new(), String::new()));
        }
    }

    fn line(&mut self, edit: Edit, bytes: &[u8], cost: &mut usize) -> Result<(), Reason> {
        let Some((old, new)) = self.sides.last_mut() else {
            return Ok(());
        };
        // Bound both the bytes and the number of short strings waiting in the queue.
        *cost = cost.saturating_add(bytes.len()).saturating_add(64);
        if *cost > 2 << 20 {
            return Err(Reason::TooLarge);
        }
        let text = std::str::from_utf8(bytes).map_err(|_error| Reason::Unreadable)?;
        (match edit {
            Edit::Added => new,
            Edit::Removed => old,
        })
        .push_str(text);
        Ok(())
    }
}

fn patch(
    header: &Header,
    reader: &mut LogReader<impl BufRead>,
) -> Result<(ObjectId, Patch), Reason> {
    let files = line_reader::read::<Hunks>(reader)?;
    let mut edits = Vec::new();
    for (file, hunks) in files {
        for (old, new) in hunks.sides {
            edits.push((file.path.clone(), old, new));
        }
    }
    Ok((header.id, edits))
}

/// Receives the position and the edited hunks of one commit.
pub type VisitPatch<'a> = dyn FnMut(usize, &Patch) -> Result<(), Reason> + 'a;

/// Visit non-merge edits before the change, with their position in the year (newest is zero).
/// Only commits that change both sides of a source file can have replacements.
///
/// # Errors
///
/// As [`super::history`], and [`Reason::TooLarge`] for oversized edits.
pub fn read_patches(
    set: &SourceSet,
    past: &History,
    work: &Work,
    take: &mut VisitPatch<'_>,
) -> Result<(), Reason> {
    visit(set, past, work, None, take)
}

/// All non-merge edits to the selected files, including additions in this change.
pub(crate) fn branch_lines(
    set: &SourceSet,
    past: &History,
    work: &Work,
    paths: &BTreeSet<&Path>,
    take: &mut VisitPatch<'_>,
) -> Result<(), Reason> {
    visit(set, past, work, Some(paths), take)
}

fn visit(
    set: &SourceSet,
    past: &History,
    work: &Work,
    paths: Option<&BTreeSet<&Path>>,
    take: &mut VisitPatch<'_>,
) -> Result<(), Reason> {
    past.is_whole()?;
    let Some(head) = past.commits.first() else {
        return Ok(());
    };
    let repository = Repository::open(&set.root, &head.id)?;
    if repository.is_partial() {
        return Err(Reason::PartialClone);
    }
    let mut positions = BTreeMap::new();
    for (at, commit) in past.commits.iter().enumerate() {
        work.draw(1 + commit.files.len() as u64)?;
        let wanted = match paths {
            Some(only) => {
                commit.parents.len() <= 1
                    && commit
                        .files
                        .iter()
                        .any(|file| only.contains(file.path.as_path()))
            }
            None => {
                commit.parents.len() == 1
                    && commit
                        .files
                        .iter()
                        .any(|file| matches!(file.lines, Some((1.., 1..))) && source(&file.path))
            }
        };
        if wanted {
            positions.insert(commit.id, at);
        }
    }
    // A replacement in the patch being checked is no evidence of an earlier move.
    if paths.is_none() {
        for own in &set.change.commits {
            work.draw(1)?;
            let id = ObjectId::parse(&own.sha).ok_or(Reason::Unreadable)?;
            positions.remove(&id);
        }
    }
    let ids: Vec<_> = positions.keys().copied().collect();
    let make = || repository.log(CommitLines::OPTIONS);
    let clock = Clock::for_year(work);
    let mut visit = |((id, mut edits), _): ((ObjectId, Patch), i64)| {
        let at = positions.remove(&id).ok_or(Reason::Unreadable)?;
        clock.draw(1 + edits.len() as u64)?;
        edits.retain(|(file, old, new)| match paths {
            Some(only) => only.contains(file.as_path()),
            None => !old.is_empty() && !new.is_empty(),
        });
        take(at, &edits)
    };
    log::read_commits(&ids, &make, patch, &clock, &mut visit)?;
    if !positions.is_empty() {
        return Err(Reason::Unreadable);
    }
    repository.check_cuts()
}
