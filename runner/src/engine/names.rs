//! The `NameTable` type, and what gives the texts of a file their numbers.

mod code_texts;
mod marks;
mod texts;

pub(super) use code_texts::CodeTexts;
pub(super) use marks::TokenMarks;
pub(super) use texts::Texts;

use std::hash::{BuildHasher, RandomState};

use super::answer::Reason;
use super::facts::NameId;
use super::slots::Slots;

/// The exact texts of a run, each once. A text keeps its number for ever.
///
/// Each worker fills its own table. One step then joins them in the order of the files, so the
/// numbers are the same for any number of threads.
#[derive(Clone, Debug, Default)]
pub struct NameTable {
    text: String,
    /// The byte after each text.
    ends: Vec<u32>,
    slots: Slots,
    hasher: RandomState,
}

impl NameTable {
    /// The number of `text`, a new one when it was not there.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] above 4 GiB of text or 4 billion texts.
    pub fn add(&mut self, text: &str) -> Result<NameId, Reason> {
        let Ok(end) = u32::try_from(self.text.len() + text.len()) else {
            return Err(Reason::TooLarge);
        };
        let hash = self.hasher.hash_one(text);
        let next = self.len();
        if next == u32::MAX {
            return Err(Reason::TooLarge);
        }
        let (all, ends) = (&self.text, &self.ends);
        let found = self
            .slots
            .find_or_add(hash, next, |number| text_at(all, ends, number) == text);
        if found == next {
            self.text.push_str(text);
            self.ends.push(end);
        }
        Ok(NameId::new(found))
    }

    /// The text of a name. Empty for a number of another table.
    #[must_use]
    pub fn name(&self, name: NameId) -> &str {
        text_at(&self.text, &self.ends, name.number())
    }

    /// The number of `text`, when some file has it.
    #[must_use]
    pub fn find(&self, text: &str) -> Option<NameId> {
        let is_equal = |number| text_at(&self.text, &self.ends, number) == text;
        let found = self.slots.find(self.hasher.hash_one(text), is_equal);
        found.map(NameId::new)
    }

    /// Only the texts by their numbers. Nothing is found in it any more, so the memory for that is
    /// free while the tables of all workers are joined.
    pub(super) fn into_texts(self) -> Self {
        Self {
            slots: Slots::default(),
            ..self
        }
    }

    /// All texts, in the order of their numbers.
    pub fn texts(&self) -> impl Iterator<Item = &str> + '_ {
        (0..self.len()).map(|number| self.name(NameId::new(number)))
    }

    /// How many texts there are.
    #[must_use]
    pub fn len(&self) -> u32 {
        // Each text but one has a byte of its own, and those are counted in 32 bits.
        u32::try_from(self.ends.len()).unwrap_or(u32::MAX)
    }

    /// True without a text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Places looked at so far. See `WorkCounts::name_steps`.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.slots.comparisons()
    }
}

fn text_at<'a>(text: &'a str, ends: &[u32], number: u32) -> &'a str {
    let index = number as usize;
    let Some(&end) = ends.get(index) else {
        return "";
    };
    let start = index.checked_sub(1).map_or(0, |before| ends[before]);
    text.get(start as usize..end as usize).unwrap_or("")
}

#[cfg(test)]
mod tests;
