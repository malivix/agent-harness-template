//! The windows that stand at several places.

use std::sync::Arc;

use super::super::answer::Reason;
use super::super::facts::{FileId, FileRecord};
use super::super::{Grouped, Work};

/// Where a window starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    pub(super) file: FileId,
    pub(super) token: u32,
}

/// The places of a window next to one of them.
pub(super) struct Near<'a> {
    /// The places, with the own one.
    pub(super) places: &'a [Place],
    /// There are more.
    pub(super) is_crowded: bool,
}

/// The windows by their hash. A window with one place has no copy and is left out: these are two
/// of three, and the search in the hashes then stays in the cache.
#[derive(Clone, Debug)]
pub(super) struct Places {
    /// Each hash once, sorted.
    hashes: Vec<u64>,
    /// The places of each hash, sorted.
    places: Grouped<Place>,
}

impl Places {
    /// The most places of a window that are compared, with the own one in the middle. Neighbours
    /// in the list of files are the likely partners.
    pub(super) const MOST: usize = 33;

    pub(super) fn new(records: &[Arc<FileRecord>], work: &Work) -> Result<Self, Reason> {
        let count: usize = records.iter().map(|record| record.copy_marks.len()).sum();
        // The sort compares each window about as often as its number has bits.
        work.draw(count as u64 * u64::from(count.max(1).ilog2() + 1))?;
        let mut all: Vec<(u64, Place)> = Vec::with_capacity(count);
        for record in records {
            let file = record.file;
            let marks = record.copy_marks.iter();
            all.extend(marks.map(|mark| {
                let token = mark.token;
                (mark.hash, Place { file, token })
            }));
        }
        all.sort_unstable();
        let mut hashes = Vec::new();
        let mut places = Vec::new();
        for group in all.chunk_by(|one, next| one.0 == next.0) {
            if group.len() > 1 {
                let number = u32::try_from(hashes.len()).map_err(|_error| Reason::TooLarge)?;
                hashes.push(group[0].0);
                places.extend(group.iter().map(|&(_, place)| (number, place)));
            }
        }
        // `Grouped` counts in 32 bits and gives nothing for more.
        if u32::try_from(places.len()).is_err() {
            return Err(Reason::TooLarge);
        }
        let lists = u32::try_from(hashes.len()).map_err(|_error| Reason::TooLarge)?;
        let places = Grouped::new(lists, &places);
        Ok(Self { hashes, places })
    }

    /// The places of `hash` around `own`.
    ///
    /// # Errors
    ///
    /// [`Reason::ChangedMeanwhile`] when the window is known and `own` is none of its places.
    pub(super) fn near(&self, hash: u64, own: Place) -> Result<Near<'_>, Reason> {
        let found = self.hashes.binary_search(&hash).ok();
        let Some(number) = found.and_then(|number| u32::try_from(number).ok()) else {
            return Ok(Near {
                places: &[],
                is_crowded: false,
            });
        };
        let all = self.places.of(number);
        let at = all.binary_search(&own);
        let at = at.map_err(|_place| Reason::ChangedMeanwhile)?;
        let last = all.len().saturating_sub(Self::MOST);
        let start = at.saturating_sub(Self::MOST / 2).min(last);
        let places = &all[start..all.len().min(start + Self::MOST)];
        Ok(Near {
            places,
            is_crowded: places.len() < all.len(),
        })
    }
}
