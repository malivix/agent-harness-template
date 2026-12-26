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

use super::answer::Reason;
use super::facts::{FileId, SourceSet};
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
        let mut all = Vec::with_capacity(files.len());
        let mut candidates = Vec::new();
        let first = into.len();
        for (number, &file) in files.iter().enumerate() {
            if self.files.binary_search(&file).is_err() {
                return Err(Reason::PartUnread);
            }
            let mut here = FileTokens::default();
            here.read(&self.sources, file, bytes, work)?;
            let mut crowded = Vec::new();
            for mark in here.marks() {
                work.draw(1)?;
                let own = Place {
                    file,
                    token: mark.token,
                };
                let near = self.places.near(mark.hash, own)?;
                if near.is_crowded {
                    crowded.push(here.position(mark.token));
                }
                work.draw(near.places.len() as u64)?;
                let others = near.places.iter().filter(|&&place| place != own);
                candidates.extend(others.map(|&place| (place.file, number, place, mark.token)));
            }
            into.push(FoundCopies {
                blocks: Vec::new(),
                doubtful: here.windows_at(&crowded),
            });
            all.push(here);
        }
        candidates.sort_unstable();
        let numbers: HashMap<FileId, usize> = files.iter().copied().zip(0..).collect();
        let mut other = FileTokens::default();
        for group in candidates.chunk_by(|one, next| one.0 == next.0) {
            let file = group[0].0;
            let known = numbers.get(&file).map(|&number| &all[number]);
            if known.is_none() {
                other.read(&self.sources, file, bytes, work)?;
            }
            let there = known.unwrap_or(&other);
            for own in group.chunk_by(|one, next| one.1 == next.1) {
                let number = own[0].1;
                let here = &all[number];
                add_blocks(
                    Files { here, there },
                    own.iter().map(|&(.., place, token)| (place, token)),
                    work,
                    &mut into[first + number].blocks,
                )?;
            }
        }
        for own in &mut into[first..] {
            own.blocks.sort_unstable();
        }
        Ok(())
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
    })
}

#[cfg(test)]
mod tests;
