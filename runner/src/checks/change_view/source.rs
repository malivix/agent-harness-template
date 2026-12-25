//! The parts of a source file, with the place of each closing bracket.

use crate::checks::duplicates::code::Part;
use crate::checks::test_integrity::proofs::closes;

pub(super) struct Source<'a> {
    pub(super) parts: Vec<Part<'a>>,
    closes: Vec<usize>,
}

impl<'a> Source<'a> {
    pub(super) fn new(parts: Vec<Part<'a>>) -> Self {
        Self {
            closes: closes(&parts),
            parts,
        }
    }

    pub(super) fn text(&self, at: usize) -> &'a str {
        let part = self.parts.get(at).map_or(&b""[..], |part| part.text);
        std::str::from_utf8(part).unwrap_or_default()
    }

    /// The text of the part `back` places before `at`.
    pub(super) fn before(&self, at: usize, back: usize) -> &'a str {
        at.checked_sub(back).map_or("", |at| self.text(at))
    }

    pub(super) fn line(&self, at: usize) -> u32 {
        self.parts.get(at).map_or(0, |part| part.line)
    }

    /// The place of the bracket that closes the one at `at`, else `at`.
    pub(super) fn close(&self, at: usize) -> usize {
        self.closes.get(at).copied().unwrap_or(at)
    }

    pub(super) fn is_word(&self, at: usize) -> bool {
        let first = self.text(at).chars().next();
        first.is_some_and(|first| first.is_alphabetic() || matches!(first, '_' | '$'))
    }
}
