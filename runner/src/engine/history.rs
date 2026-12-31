//! The past commits of a project.

mod clock;
mod commit_facts;
mod commit_kind;
mod commit_lines;
mod commit_reader;
mod fact;
mod file_change;
mod file_lines;
mod history_scope;
mod line_reader;
mod log;
mod log_reader;
mod patches;
pub(crate) use patches::branch_lines;
pub use patches::{Patch, VisitPatch, read_patches};
mod recall;
mod repository;
mod title;

pub use commit_facts::CommitFacts;
pub use commit_kind::CommitKind;
pub use commit_lines::CommitLines;
pub use file_change::FileChange;
pub use file_lines::FileLines;
pub use history_scope::HistoryScope;

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use super::Work;
use super::answer::{Origin, Reason};
use super::facts::{ObjectId, SourceSet};
use crate::store::Store;
use clock::Clock;
use fact::Fact as _;
use recall::{Recall, Recalled, Trust};
use repository::{Dated, Repository};

/// Commits with their files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    /// The commits, newest first.
    pub commits: Vec<CommitFacts>,
    /// The Unix time at which the oldest one was made, or `i64::MAX` without a commit. The time of
    /// an author can lie before it.
    pub reaches_back_to: i64,
    /// All of the scope is here. False when a shallow clone is cut within it, or when a year has
    /// more commits than are read.
    pub complete: bool,
    /// Whether some came from the store.
    pub origin: Origin,
}

impl History {
    /// False when the clone has only the names of the changed files.
    #[must_use]
    pub fn has_lines(&self) -> bool {
        let mut files = self
            .commits
            .iter()
            .flat_map(|commit| &commit.files)
            .peekable();
        files.peek().is_none() || files.any(|file| file.lines.is_some())
    }

    /// Whether all commits of the scope are here.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`] when a year has more commits than are read, and
    /// [`Reason::ShallowHistory`] when the clone is cut within it.
    pub fn is_whole(&self) -> Result<(), Reason> {
        match self.complete {
            true => Ok(()),
            false if self.commits.len() >= MOST => Err(Reason::WorkLimit),
            false => Err(Reason::ShallowHistory),
        }
    }
}

/// The first lines of at most `most` commits before the change, newest first. A merge has none: a tool
/// wrote it. Nothing of it is stored.
///
/// # Errors
///
/// As [`history`] with [`HistoryScope::ThisChange`].
pub fn headers_before(
    sources: &SourceSet,
    most: usize,
    work: &Work,
) -> Result<Vec<String>, Reason> {
    let bases = sources.change.bases.as_ref().map_err(|reason| *reason)?;
    let first = bases.first().ok_or(Reason::NoMergeBase)?;
    let base = ObjectId::parse(first).ok_or(Reason::Unreadable)?;
    let headers = Repository::open(&sources.root, &base)?.headers(&base, most)?;
    work.draw(headers.len() as u64)?;
    Ok(headers)
}

const DAY: i64 = 24 * 60 * 60;
/// How far back [`HistoryScope::Year`] goes, from the newest commit and not from now: so the same
/// head has the same history on each day.
const YEAR: i64 = 365 * DAY;
/// The most commits of [`HistoryScope::Year`].
const MOST: usize = 5_000;

/// Reads the commits of `scope`. With [`HistoryScope::ThisChange`] it never opens the store, so a
/// gate cannot rest on a stored row.
///
/// Git is asked with fixed options, so settings of the user and other files in the checkout change
/// no fact. A merge has no files.
///
/// # Errors
///
/// [`Reason::NoMergeBase`] without a head or without a base of the change,
/// [`Reason::ShallowHistory`] when the clone is cut in the middle of the change or right at the
/// head, [`Reason::PartialClone`] when the clone does not even hold the names of the files,
/// [`Reason::ChangedMeanwhile`], [`Reason::Deadline`], [`Reason::WorkLimit`], or
/// [`Reason::Unreadable`] when Git fails.
pub fn history(
    sources: &SourceSet,
    scope: HistoryScope,
    store: &Store,
    work: &Work,
) -> Result<History, Reason> {
    let head = sources.change.head.as_deref().ok_or(Reason::NoMergeBase)?;
    let head = ObjectId::parse(head).ok_or(Reason::Unreadable)?;
    let repository = Repository::open(&sources.root, &head)?;
    let found = match scope {
        HistoryScope::ThisChange => {
            let bases = sources.change.bases.as_ref().map_err(|reason| *reason)?;
            this_change(&repository, &head, bases, &Clock::for_change(work))
        }
        HistoryScope::Year => year(&repository, &head, store, &Clock::for_year(work)),
    };
    found.map_err(|reason| {
        // Git was told to fetch nothing, so it fails where an object is missing.
        if reason == Reason::Unreadable && repository.is_partial() {
            Reason::PartialClone
        } else {
            reason
        }
    })
}

fn this_change(
    repository: &Repository,
    head: &ObjectId,
    bases: &[String],
    clock: &Clock<'_>,
) -> Result<History, Reason> {
    let bases: Option<Vec<ObjectId>> = bases.iter().map(|base| ObjectId::parse(base)).collect();
    let bases = bases.ok_or(Reason::Unreadable)?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let mut commits = Vec::new();
    // No commit reaches back to nowhere.
    let mut reaches_back_to = i64::MAX;
    let mut take = |(commit, time): (CommitFacts, i64)| {
        clock.draw(commit.steps())?;
        reaches_back_to = reaches_back_to.min(time);
        commits.push(commit);
        Ok(())
    };
    if repository.is_partial() {
        let (command, parse) = (repository.log(NAMES), commit_reader::names);
        log::read_range((head, &bases), command, parse, clock, &mut take)?;
    } else {
        let command = repository.log(CommitFacts::OPTIONS);
        let parse = commit_reader::commit;
        log::read_range((head, &bases), command, parse, clock, &mut take)?;
    }
    repository.check_cuts()?;
    if commits.iter().any(|commit| repository.is_cut(&commit.id)) {
        return Err(Reason::ShallowHistory);
    }
    Ok(History {
        commits,
        reaches_back_to,
        complete: true,
        origin: Origin::Fresh,
    })
}

/// Only names, for a clone without the old files: a renamed file is known when its text is equal.
const NAMES: &[&str] = &["-M100%"];

fn year(
    repository: &Repository,
    head: &ObjectId,
    store: &Store,
    clock: &Clock<'_>,
) -> Result<History, Reason> {
    let mut listed = repository.list(head, MOST)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_secs().try_into().unwrap_or(i64::MAX));
    let (in_scope, since, has_all) = span(&listed, now);
    listed.truncate(in_scope);
    listed.retain(|commit| !repository.is_cut(&commit.id));
    if listed.is_empty() {
        return Err(Reason::ShallowHistory);
    }
    let times = listed.iter().map(|commit| commit.time);
    let oldest = times.filter(|&time| time >= since).min();
    let ids: Vec<ObjectId> = listed.iter().map(|commit| commit.id).collect();
    let recalled = if repository.is_partial() {
        names(repository, &ids, clock)?
    } else {
        let recall = Recall {
            repository,
            store,
            clock,
        };
        recall.facts::<CommitFacts>(&ids, Trust::Stored, &|_| true)?
    };
    repository.check_cuts()?;
    let pairs = recalled.facts.iter().zip(&recalled.is_stored);
    let stored = pairs.filter(|(_, is_stored)| **is_stored);
    let oldest_stored = stored.map(|(commit, _)| commit.time).min();
    Ok(History {
        reaches_back_to: oldest.unwrap_or(since),
        complete: has_all && in_scope == recalled.facts.len(),
        origin: oldest_stored.map_or(Origin::Fresh, |time| Origin::Stored { oldest: time }),
        commits: recalled.facts,
    })
}

/// How many of the commits, which Git lists by time as far as the parents allow, belong to the
/// year, when it began, and whether no more of them can stand behind the last one.
fn span(listed: &[Dated], now: i64) -> (usize, i64, bool) {
    // A clock that was wrong once can put a commit into the future, and then all others would be
    // too old. Clocks differ by some hours at most. When all are too new, the own clock is wrong.
    let latest = now.saturating_add(DAY);
    let is_possible = |commit: &&Dated| commit.time <= latest;
    let newest = listed.iter().filter(is_possible).map(|it| it.time).max();
    let latest = newest.map_or(i64::MAX, |_| latest);
    let newest = newest.or_else(|| listed.iter().map(|it| it.time).max());
    let since = newest.unwrap_or(now).saturating_sub(YEAR);
    // An older one before the last one of the year has a wrong time: what it stands on is newer.
    let last = listed
        .iter()
        .rposition(|commit| (since..=latest).contains(&commit.time));
    let has_all = listed.len() < MOST || listed.last().is_some_and(|oldest| oldest.time < since);
    (last.map_or(0, |last| last + 1), since, has_all)
}

/// The commits of a partial clone. They are not stored: their lines are missing.
fn names(
    repository: &Repository,
    ids: &[ObjectId],
    clock: &Clock<'_>,
) -> Result<Recalled<CommitFacts>, Reason> {
    let mut found = BTreeMap::new();
    let mut take = |(commit, _): (CommitFacts, i64)| {
        clock.draw(commit.steps())?;
        found.insert(commit.id, commit);
        Ok(())
    };
    let make = || repository.log(NAMES);
    log::read_commits(ids, &make, commit_reader::names, clock, &mut take)?;
    let in_order = ids.iter().map(|id| found.remove(id));
    let facts: Option<Vec<CommitFacts>> = in_order.collect();
    Ok(Recalled {
        is_stored: vec![false; ids.len()],
        facts: facts.ok_or(Reason::Unreadable)?,
    })
}

/// The changed lines of commits of `history`, in the same order. They cost more than the commits,
/// so only a row that compares lines asks for them. A file that is no text has none.
///
/// Stored lines are used only when commits of `history` came from the store too. So lines of
/// [`HistoryScope::ThisChange`] are always fresh, and `History::origin` holds for them as well.
///
/// # Errors
///
/// As [`history`], and [`Reason::PartialClone`] in each partial clone.
pub fn commit_lines(
    sources: &SourceSet,
    history: &History,
    store: &Store,
    work: &Work,
) -> Result<Vec<CommitLines>, Reason> {
    let Some(first) = history.commits.first() else {
        return Ok(Vec::new());
    };
    let repository = Repository::open(&sources.root, &first.id)?;
    if repository.is_partial() {
        return Err(Reason::PartialClone);
    }
    let (trust, clock) = match history.origin {
        Origin::Fresh => (Trust::OnlyGit, Clock::for_change(work)),
        Origin::Stored { .. } => (Trust::Stored, Clock::for_year(work)),
    };
    let by_id: BTreeMap<ObjectId, &CommitFacts> = history
        .commits
        .iter()
        .map(|commit| (commit.id, commit))
        .collect();
    // Lines that do not belong to the counted ones would put a line into the wrong file.
    let fits = |lines: &CommitLines| {
        by_id
            .get(&lines.id)
            .is_some_and(|commit| fits(commit, lines))
    };
    let ids: Vec<ObjectId> = history.commits.iter().map(|commit| commit.id).collect();
    let recall = Recall {
        repository: &repository,
        store,
        clock: &clock,
    };
    let lines = recall.facts::<CommitLines>(&ids, trust, &fits)?.facts;
    repository.check_cuts()?;
    if lines.iter().all(fits) {
        Ok(lines)
    } else {
        Err(Reason::Unreadable)
    }
}

/// Whether `lines` has the files of `commit` with as many lines as Git counted.
fn fits(commit: &CommitFacts, lines: &CommitLines) -> bool {
    let count = |all: &[u64]| u32::try_from(all.len()).ok();
    let mut pairs = commit.files.iter().zip(&lines.files);
    commit.files.len() == lines.files.len()
        && pairs.all(|(file, hashes)| {
            let (added, removed) = file.lines.unwrap_or_default();
            count(&hashes.added) == Some(added) && count(&hashes.removed) == Some(removed)
        })
}

#[cfg(test)]
mod tests;
