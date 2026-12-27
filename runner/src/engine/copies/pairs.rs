//! From windows with the same hash in two files to the blocks around them.

use super::super::Work;
use super::super::answer::Reason;
use super::file_tokens::FileTokens;
use super::places::Place;
use super::tables::tables;
use super::{CopyBlock, CopyIndex};

/// Equal tokens: the position in the file that was asked for, the one in the other file, and how
/// many.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Match {
    here: usize,
    there: usize,
    length: usize,
}

impl Match {
    /// Both places of `other` lie inside those of `self`.
    fn holds(&self, other: &Self) -> bool {
        let inside = |own: usize, its: usize| own <= its && its + other.length <= own + self.length;
        inside(self.here, other.here) && inside(self.there, other.there)
    }
}

/// The file that was asked for and one that shares windows with it, which can be the same.
#[derive(Clone, Copy)]
pub(super) struct Files<'a> {
    pub(super) here: &'a FileTokens,
    pub(super) there: &'a FileTokens,
}

impl Files<'_> {
    fn is_one(self) -> bool {
        self.here.file == self.there.file
    }
}

/// Adds the blocks that both files share. `candidates` are places in `there`, each with the token
/// in `here` whose window has the same hash.
pub(super) fn add_blocks(
    files: Files<'_>,
    candidates: impl Iterator<Item = (Place, u32)>,
    work: &Work,
    into: &mut Vec<CopyBlock>,
) -> Result<(), Reason> {
    let Files { here, there } = files;
    let mut pairs = Vec::new();
    for (place, token) in candidates {
        let (own, its) = (here.position(token), there.position(place.token));
        // In one file a pair can come from each side, and one of them is enough.
        let is_turned = files.is_one() && its < own;
        pairs.push(if is_turned { (its, own) } else { (own, its) });
    }
    let mut found = Vec::new();
    // The distance of the last match, and where it ended.
    let mut last = (0, 0);
    for (distance, at) in anchors(files, &pairs) {
        if last.0 == distance && at < last.1 {
            continue;
        }
        let start = distance + at - there.kinds.len();
        let matched = longest(&here.kinds, &there.kinds, (start, at));
        work.draw(matched.length as u64 + 1)?;
        last = (distance, matched.there + matched.length);
        if matched.length < CopyIndex::MIN_TOKENS as usize {
            continue;
        }
        found.push(matched);
        if files.is_one() {
            found.push(Match {
                here: matched.there,
                there: matched.here,
                ..matched
            });
        }
    }
    let kept = without_shifted(found, work)?;
    into.extend(kept.iter().map(|matched| CopyBlock {
        here: here.span(matched.here, matched.length),
        there: there.span(matched.there, matched.length),
        tokens: u32::try_from(matched.length).unwrap_or(u32::MAX),
    }));
    Ok(())
}

/// Where the comparison starts, sorted: the distance of both places and the one in `there`. The
/// distance is counted from the end of `there`, so it is never negative.
///
/// Two windows in two tables say little about where the tables fit. When a copy goes on beyond the
/// tables, they start together or end together, so those two places are compared.
fn anchors(files: Files<'_>, pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let size = files.there.kinds.len();
    let own_tables = tables(&files.here.kinds, pairs.iter().map(|pair| pair.0).collect());
    let its_tables = tables(
        &files.there.kinds,
        pairs.iter().map(|pair| pair.1).collect(),
    );
    let mut found = Vec::with_capacity(pairs.len());
    let mut add = |own: usize, its: usize| found.push((own + size - its, its));
    for &(own, its) in pairs {
        match (own_tables.at(own), its_tables.at(its)) {
            (Some(first), Some(second)) if files.is_one() && first == second => {
                add(first.start, first.start + first.period);
            }
            (Some(first), Some(second)) if first.period == second.period => {
                // Each one from its start, at the first place in the other that fits.
                let (before, after) = (own - first.start, its - second.start);
                add(first.start, second.start + first.shift(before, after));
                add(first.start + first.shift(after, before), second.start);
                add(first.end - 1, second.end - 1);
            }
            _ => add(own, its),
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The longest run of equal tokens over both places. Empty when these two differ.
fn longest(here: &[u16], there: &[u16], at: (usize, usize)) -> Match {
    let equal = |pair: &(&u16, &u16)| pair.0 == pair.1;
    let after = here[at.0..]
        .iter()
        .zip(&there[at.1..])
        .take_while(equal)
        .count();
    let before = here[..at.0].iter().rev().zip(there[..at.1].iter().rev());
    let before = if after == 0 {
        0
    } else {
        before.take_while(equal).count()
    };
    Match {
        here: at.0 - before,
        there: at.1 - before,
        length: before + after,
    }
}

/// Drops each match that lies inside another one with both places.
fn without_shifted(mut all: Vec<Match>, work: &Work) -> Result<Vec<Match>, Reason> {
    all.sort_unstable_by_key(|found| (found.here, usize::MAX - found.length));
    let mut kept = Vec::with_capacity(all.len());
    // Those that can still hold a later one.
    let mut open: Vec<Match> = Vec::new();
    for found in all {
        work.draw(open.len() as u64 + 1)?;
        open.retain(|other| other.here + other.length > found.here);
        if !open.iter().any(|other| other.holds(&found)) {
            open.push(found);
            kept.push(found);
        }
    }
    Ok(kept)
}
