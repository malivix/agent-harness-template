//! From equal text to copies that are worth a word.
//!
//! The search gives blocks of equal shapes anywhere in two files. What counts as a copy is what
//! the check `duplicates` found out (R-385): code inside of one function on each side, that shares
//! most of its names and is no table.

use std::collections::{BTreeSet, HashSet};

use super::code::Code;
use crate::engine::{CopyBlock, CopyIndex};

/// The lowest share, in percent, of names and values that both places write the same.
const SAME_NAMES: usize = 70;

/// How many tokens one form has.
const FORM: usize = 6;

/// The lowest share, in percent, of tokens that start a form not seen before in the copy. A long
/// one needs no more of them than one of twice the smallest size.
const VARIETY: usize = 50;

/// The fewest tokens of a copy.
pub(super) const LEAST: usize = CopyIndex::MIN_TOKENS as usize;

/// Equal shapes at two places, each inside of one function. The places are positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Twin {
    pub(super) here: usize,
    pub(super) there: usize,
    pub(super) length: usize,
}

/// The two files of a block. They can be the same.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pair<'a> {
    pub(super) here: &'a Code,
    pub(super) there: &'a Code,
}

impl Pair<'_> {
    /// The copies in `block`, cut where a function ends on one of the sides and where `is_wanted`
    /// says no to a position here.
    pub(super) fn twins(self, block: &CopyBlock, is_wanted: impl Fn(usize) -> bool) -> Vec<Twin> {
        let here = self.here.position(block.here.token);
        let there = self.there.position(block.there.token);
        let owners = |step: usize| {
            let own = self.here.tokens.get(here + step)?.function?;
            let its = self.there.tokens.get(there + step)?.function?;
            is_wanted(here + step).then_some((own, its))
        };
        let mut found = Vec::new();
        let (mut start, mut last) = (0, None);
        let length = block.tokens as usize;
        for step in 0..=length {
            let now = if step < length { owners(step) } else { None };
            if now == last && step < length {
                continue;
            }
            if last.is_some() {
                let twin = Twin {
                    here: here + start,
                    there: there + start,
                    length: self.without_overlap(here, there, step - start),
                };
                found.extend(Some(twin).filter(|twin| self.is_copy(twin)));
            }
            (start, last) = (step, now);
        }
        found
    }

    /// Which function here shares tokens of the block with which one there.
    pub(super) fn functions(self, block: &CopyBlock) -> BTreeSet<(u32, u32)> {
        let here = self.here.position(block.here.token);
        let there = self.there.position(block.there.token);
        let owners = |step: usize| {
            let own = self.here.tokens.get(here + step)?.function?;
            let its = self.there.tokens.get(there + step)?.function?;
            let is_other = self.here.file != self.there.file || own != its;
            is_other.then_some((own, its))
        };
        (0..block.tokens as usize).filter_map(owners).collect()
    }

    /// Two copies that overlap are one text that repeats itself.
    fn without_overlap(self, here: usize, there: usize, length: usize) -> usize {
        if self.here.file == self.there.file {
            length.min(here.abs_diff(there))
        } else {
            length
        }
    }

    fn is_copy(self, twin: &Twin) -> bool {
        if twin.length < LEAST {
            return false;
        }
        let shapes = &self.here.tokens[twin.here..twin.here + twin.length];
        let names = shapes.iter().filter(|own| own.can_differ()).count();
        let mut forms = HashSet::new();
        for form in shapes.windows(FORM) {
            forms.insert([0, 1, 2, 3, 4, 5].map(|at| form[at].shape));
        }
        self.same_names(twin) * 100 >= names * SAME_NAMES
            && forms.len() * 100 >= twin.length.min(2 * LEAST) * VARIETY
    }

    /// How many names and values both places write the same.
    pub(super) fn same_names(self, twin: &Twin) -> usize {
        let steps = 0..twin.length;
        let is_same = |&step: &usize| {
            let own = self.here.tokens[twin.here + step];
            own.can_differ() && self.is_equal(twin, step)
        };
        steps.filter(is_same).count()
    }

    /// Both places have the same text `step` tokens after their start.
    pub(super) fn is_equal(self, twin: &Twin, step: usize) -> bool {
        self.here.text(twin.here + step) == self.there.text(twin.there + step)
    }
}
