//! Finds equal text.
//!
//! A record keeps the hash of about one window of tokens in 16, chosen so that two equal runs of
//! 60 tokens always share one. [`CopyIndex`] sorts those that stand at several places. A search
//! starts from the windows of the files that somebody asks for, reads each file that shares one, and
//! compares the tokens from there to both sides. So a hash only proposes, and what is reported was compared.
//!
//! An array of all suffixes of the project would need no choice of windows and no limit for a
//! crowded one. But it needs the tokens of all files in memory, and on projects of 3 to 20 million
//! tokens it took more than 30 times as long to make.

mod copy_block;
mod copy_span;
mod file_tokens;
mod found_copies;
mod pairs;
mod places;
mod tables;

pub use copy_block::CopyBlock;
pub use copy_span::CopySpan;
pub use found_copies::FoundCopies;

use std::collections::HashMap;
use std::sync::Arc;

use super::answer::{LineRange, Reason};
use super::facts::{FileId, SourceSet};
use super::project::workers::in_runs;
use super::{ByteSource, Project, Work};
use file_tokens::FileTokens;
use pairs::{Files, add_blocks};
use places::{Place, Places};

/// How many files are searched at once. Their tokens stay in memory.
const TOGETHER: usize = 256;

/// The places of each window of tokens in the project.
#[derive(Clone, Debug)]
pub struct CopyIndex {
    sources: Arc<SourceSet>,
    /// The files with a record, sorted.
    files: Vec<FileId>,
    places: Places,
    threads: usize,
}

/// The file of a place that shares a window, the number of the asked file, the place, and the token
/// of the asked file.
type Candidate = (FileId, usize, Place, u32);

/// A file that somebody asks for.
struct Asked {
    tokens: FileTokens,
    candidates: Vec<Candidate>,
    doubtful: Vec<LineRange>,
}

impl CopyIndex {
    /// The fewest tokens of a block. From this length on two equal runs always share a window.
    pub const MIN_TOKENS: u32 = 60;

    /// The blocks of each of `files` that also stand elsewhere, only the longest of each run, in the
    /// order of `files`. The windows give candidates, and `bytes` gives the text that is compared.
    /// Files that are searched together read each partner once.
    ///
    /// - The two places of a block that repeats itself overlap.
    /// - A block whose two places lie inside those of another one is left out: that is the same
    ///   copy, shifted. So 1,000 equal functions in a row are one long block, seen from each end.
    /// - Of a table, which repeats within 30 tokens, only the places are here that fit best, and
    ///   none when it is short and only repeats itself.
    /// - A window at more than 33 places is compared with the nearest in the list of files, and its
    ///   lines are in [`FoundCopies::doubtful`].
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`], [`Reason::Deadline`], [`Reason::PartUnread`] for a file without a
    /// record, [`Reason::ChangedMeanwhile`] when the text is not the one of the record, or the
    /// error of `bytes`.
    pub fn search(
        &self,
        files: &[FileId],
        bytes: &dyn ByteSource,
        work: &Work,
    ) -> Result<Vec<FoundCopies>, Reason> {
        let mut found = Vec::with_capacity(files.len());
        for part in files.chunks(TOGETHER) {
            self.search_together(part, (bytes, work), &mut found)?;
        }
        Ok(found)
    }

    fn search_together(
        &self,
        files: &[FileId],
        (bytes, work): (&dyn ByteSource, &Work),
        into: &mut Vec<FoundCopies>,
    ) -> Result<(), Reason> {
        let asked = in_runs(
            (self.threads, files.len()),
            work,
            || (),
            |run, (), part| {
                let made = files[run.clone()].iter().zip(run);
                let made = made.map(|(&file, number)| self.asked(file, number, (bytes, part)));
                made.collect::<Result<Vec<_>, _>>()
            },
        )?;
        let mut all = Vec::with_capacity(files.len());
        let mut candidates = Vec::new();
        let first = into.len();
        for own in asked.into_iter().flatten() {
            all.push(own.tokens);
            candidates.extend(own.candidates);
            into.push(FoundCopies {
                blocks: Vec::new(),
                doubtful: own.doubtful,
            });
        }
        candidates.sort_unstable();
        let numbers: HashMap<FileId, usize> = files.iter().copied().zip(0..).collect();
        let partners: Vec<&[Candidate]> =
            candidates.chunk_by(|one, next| one.0 == next.0).collect();
        let blocks = in_runs(
            (self.threads, partners.len()),
            work,
            FileTokens::default,
            |run, other, part| {
                let mut found = Vec::new();
                for group in &partners[run] {
                    let file = group[0].0;
                    let known = numbers.get(&file).map(|&number| &all[number]);
                    if known.is_none() {
                        other.read(&self.sources, file, bytes, part)?;
                    }
                    let there = known.unwrap_or(other);
                    for own in group.chunk_by(|one, next| one.1 == next.1) {
                        let number = own[0].1;
                        let here = &all[number];
                        let places = own.iter().map(|&(.., place, token)| (place, token));
                        let mut same = Vec::new();
                        add_blocks(Files { here, there }, places, part, &mut same)?;
                        found.push((number, same));
                    }
                }
                Ok(found)
            },
        )?;
        for (number, own) in blocks.into_iter().flatten() {
            into[first + number].blocks.extend(own);
        }
        for own in &mut into[first..] {
            own.blocks.sort_unstable();
        }
        Ok(())
    }

    /// Reads a file that somebody asks for, and finds what shares a window with it. `number` is its
    /// place among those that are searched together.
    fn asked(
        &self,
        file: FileId,
        number: usize,
        (bytes, work): (&dyn ByteSource, &Work),
    ) -> Result<Asked, Reason> {
        if self.files.binary_search(&file).is_err() {
            return Err(Reason::PartUnread);
        }
        let mut tokens = FileTokens::default();
        tokens.read(&self.sources, file, bytes, work)?;
        let (mut crowded, mut candidates) = (Vec::new(), Vec::new());
        for mark in tokens.marks() {
            work.draw(1)?;
            let own = Place {
                file,
                token: mark.token,
            };
            let near = self.places.near(mark.hash, own)?;
            if near.is_crowded {
                crowded.push(tokens.position(mark.token));
            }
            work.draw(near.places.len() as u64)?;
            let others = near.places.iter().filter(|&&place| place != own);
            candidates.extend(others.map(|&place| (place.file, number, place, mark.token)));
        }
        Ok(Asked {
            doubtful: tokens.windows_at(&crowded),
            tokens,
            candidates,
        })
    }
}

/// Joins the windows of all files.
///
/// # Errors
///
/// [`Reason::WorkLimit`] or [`Reason::Deadline`].
pub fn copy_index(project: &Project, work: &Work) -> Result<CopyIndex, Reason> {
    let records = project.records();
    Ok(CopyIndex {
        sources: Arc::clone(project.sources()),
        files: records.iter().map(|record| record.file).collect(),
        places: Places::new(records, work)?,
        threads: project.threads(),
    })
}

#[cfg(test)]
mod tests;
