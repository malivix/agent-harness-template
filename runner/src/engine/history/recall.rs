//! Facts of commits: out of the store where it has them, and from Git where not.

use std::collections::BTreeMap;
use std::hash::{BuildHasher as _, RandomState};

use super::super::answer::Reason;
use super::super::facts::ObjectId;
use super::clock::Clock;
use super::fact::Fact;
use super::log::read_commits;
use super::repository::Repository;
use crate::store::{Key, Store, StoredRows};

/// Stored commits that each run computes again. It finds wide damage and not a single false row.
const SAMPLE: usize = 4;
/// A larger row is not stored. Whoever adds nine million lines in a commit can wait for Git.
const LARGEST_ROW: usize = 32 << 20;

/// Facts in the order in which they were asked for, and for each whether it was stored.
#[derive(Debug)]
pub(super) struct Recalled<T> {
    pub(super) facts: Vec<T>,
    pub(super) is_stored: Vec<bool>,
}

/// Where facts come from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recall<'a> {
    pub(super) repository: &'a Repository,
    pub(super) store: &'a Store,
    pub(super) clock: &'a Clock<'a>,
}

/// Whether stored rows may be used. New ones are stored in any case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Trust {
    Stored,
    OnlyGit,
}

/// A fact that is known so far.
#[derive(Debug)]
struct Known<T> {
    fact: T,
    is_stored: bool,
}

type Facts<T> = BTreeMap<ObjectId, Known<T>>;

impl Recall<'_> {
    /// The facts of `commits`. A stored one that does not pass `fits` counts as missing.
    ///
    /// What was read before an error is stored, so the next run gets further.
    pub(super) fn facts<T: Fact>(
        &self,
        commits: &[ObjectId],
        trust: Trust,
        fits: &dyn Fn(&T) -> bool,
    ) -> Result<Recalled<T>, Reason> {
        let context = self.repository.context(T::KIND, T::OPTIONS);
        let mut rows = context.map(|context| match trust {
            Trust::Stored => self.store.rows(T::KIND, &context),
            Trust::OnlyGit => StoredRows::none(T::KIND, context),
        });
        let mut known = Facts::new();
        for &id in commits {
            let row = rows.as_ref().and_then(|rows| T::stored(rows, id));
            if let Some(fact) = row.filter(|fact| fits(fact)) {
                let is_stored = true;
                known.insert(id, Known { fact, is_stored });
            }
        }
        let sample = sample(commits, &known);
        let mut asked = missing(commits, |id| known.contains_key(id));
        asked.extend(&sample);
        let mut fresh = BTreeMap::new();
        let mut done = self.read(&asked, &mut fresh);
        if let Some(old) = &rows
            && has_difference(&sample, &known, &fresh)
        {
            self.store.refute(old.kind());
            rows = Some(StoredRows::none(old.kind(), *old.context()));
            // Nobody knows how many others are wrong, so none is used.
            known.clear();
            let rest = missing(commits, |id| fresh.contains_key(id));
            done = done.and_then(|()| self.read(&rest, &mut fresh));
        }
        if let Some(rows) = &rows {
            let new = fresh
                .values()
                .filter(|fact| !known.contains_key(&fact.id()));
            self.keep(rows, new)?;
        }
        done?;
        for (id, fact) in fresh {
            let is_stored = false;
            known.insert(id, Known { fact, is_stored });
        }
        in_order(commits, known)
    }

    fn read<T: Fact>(
        &self,
        commits: &[ObjectId],
        fresh: &mut BTreeMap<ObjectId, T>,
    ) -> Result<(), Reason> {
        let make = || self.repository.log(T::OPTIONS);
        let mut take = |(fact, _): (T, i64)| {
            let steps = fact.steps();
            fresh.insert(fact.id(), fact);
            self.clock.draw(steps)
        };
        read_commits(commits, &make, T::read, self.clock, &mut take)
    }

    /// Stores new facts, unless a cut of the clone moved while Git read them.
    fn keep<'a, T: Fact + 'a>(
        &self,
        rows: &StoredRows,
        new: impl Iterator<Item = &'a T>,
    ) -> Result<(), Reason> {
        self.repository.check_cuts()?;
        // One that does not fit is computed again each time.
        let row = |fact: &T| {
            let row = fact.encode().ok()?;
            (row.len() <= LARGEST_ROW).then(|| (Key::of_commit(&fact.id()), row))
        };
        self.store.add(rows, &new.filter_map(row).collect());
        Ok(())
    }
}

fn missing(commits: &[ObjectId], is_there: impl Fn(&ObjectId) -> bool) -> Vec<ObjectId> {
    commits.iter().filter(|id| !is_there(id)).copied().collect()
}

/// True when the stored fact of a sampled commit is not the one that Git gives.
fn has_difference<T: Fact>(
    sample: &[ObjectId],
    known: &Facts<T>,
    fresh: &BTreeMap<ObjectId, T>,
) -> bool {
    sample.iter().any(|id| {
        let both = known.get(id).zip(fresh.get(id));
        both.is_some_and(|(stored, truth)| stored.fact != *truth)
    })
}

/// Some stored commits, other ones in each run.
fn sample<T>(commits: &[ObjectId], known: &Facts<T>) -> Vec<ObjectId> {
    let random = RandomState::new();
    let stored = commits.iter().filter(|id| known.contains_key(id));
    let mut ranked: Vec<(u64, ObjectId)> = stored.map(|id| (random.hash_one(id), *id)).collect();
    if ranked.len() > SAMPLE {
        ranked.select_nth_unstable(SAMPLE);
        ranked.truncate(SAMPLE);
    }
    ranked.into_iter().map(|(_, id)| id).collect()
}

/// One fact for each commit, or an error: a commit that nobody has read must not go unseen.
fn in_order<T>(commits: &[ObjectId], mut known: Facts<T>) -> Result<Recalled<T>, Reason> {
    let mut all = Recalled {
        facts: Vec::with_capacity(commits.len()),
        is_stored: Vec::with_capacity(commits.len()),
    };
    for id in commits {
        let found = known.remove(id).ok_or(Reason::Unreadable)?;
        all.facts.push(found.fact);
        all.is_stored.push(found.is_stored);
    }
    Ok(all)
}
