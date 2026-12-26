//! The `FileNames` type.

use std::hash::{BuildHasher, RandomState};

use crate::engine::slots::Slots;

/// The names of one file, numbered in the order in which they first appear.
///
/// The first numbers belong to the words that the lexer gives to `Scanner::new`: those that its
/// language reserves only in some places. So a tree reader compares a number and not a text to
/// see `match` in Python or `type` in TypeScript.
///
/// A name is kept as its place in the file. The start value of the hash is random, and each hit
/// is compared as text, so prepared names cost no extra work and two names are never mixed up.
#[derive(Clone, Debug, Default)]
pub struct FileNames {
    words: &'static [&'static str],
    /// First byte and byte after the last one, for the names after `words`.
    spans: Vec<(u32, u32)>,
    slots: Slots,
    hasher: RandomState,
}

impl FileNames {
    /// Forgets all names and takes `words` as the first ones.
    pub(in crate::engine) fn restart(&mut self, words: &'static [&'static str]) {
        self.spans.clear();
        self.slots.clear();
        self.words = words;
        for (number, word) in (0..).zip(words) {
            let hash = self.hasher.hash_one(word.as_bytes());
            self.slots.find_or_add(hash, number, |_| false);
        }
    }

    /// The number of the name at these bytes of `text`.
    pub(in crate::engine) fn add(&mut self, text: &[u8], start: u32, end: u32) -> u32 {
        let name = text.get(start as usize..end as usize).unwrap_or_default();
        let hash = self.hasher.hash_one(name);
        let next = self.len();
        let (words, spans) = (self.words, &self.spans);
        let found = self.slots.find_or_add(hash, next, |number| {
            text_of(words, spans, number, text) == name
        });
        if found == next {
            self.spans.push((start, end));
        }
        found
    }

    /// The text of a name. `text` is the file that the names come from.
    #[must_use]
    pub fn text<'a>(&self, number: u32, text: &'a [u8]) -> &'a [u8] {
        text_of(self.words, &self.spans, number, text)
    }

    /// How many numbers are in use, with those of the words.
    #[must_use]
    pub fn len(&self) -> u32 {
        // A file has at most 2 million tokens.
        u32::try_from(self.words.len() + self.spans.len()).unwrap_or(u32::MAX)
    }

    /// True without a word and a name.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn text_of<'a>(
    words: &'static [&'static str],
    spans: &[(u32, u32)],
    number: u32,
    text: &'a [u8],
) -> &'a [u8] {
    let index = number as usize;
    if let Some(word) = words.get(index) {
        return word.as_bytes();
    }
    match spans.get(index - words.len()) {
        Some(&(start, end)) => text.get(start as usize..end as usize).unwrap_or_default(),
        None => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_come_first_and_equal_names_share_a_number() {
        let text = b"match abc match abc xyz";
        let mut names = FileNames::default();
        names.restart(&["type", "match"]);
        let numbers: Vec<u32> = [(0, 5), (6, 9), (10, 15), (16, 19), (20, 23)]
            .iter()
            .map(|&(start, end)| names.add(text, start, end))
            .collect();
        assert_eq!(numbers, [1, 2, 1, 2, 3]);
        assert_eq!(names.text(0, text), b"type");
        assert_eq!(names.text(3, text), b"xyz");
        assert_eq!(names.text(99, text), b"");
        names.restart(&[]);
        assert!(names.is_empty());
        assert_eq!(names.add(text, 20, 23), 0);
    }
}
