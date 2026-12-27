//! Whether the project holds a text more often now than at a merge base.

use std::collections::HashMap;
use std::ops::Range;

use super::code::{Code, Codes};
use super::twins::LEAST;
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Place, Reason};
use crate::engine::facts::{CopyMark, SideSet};

/// How many tokens a window of the engine has.
pub(super) const WINDOW: usize = LEAST / 2;

/// How many more windows of each hash the product has now than at one merge base.
pub(super) type Growth = HashMap<u64, i64>;

/// Counts the windows of the files that differ between the merge base at this position and now. A
/// copy that moves from a test into the product is new there.
pub(super) fn growth(codes: &Codes<'_>, base: &Project, at: usize) -> Growth {
    let view = codes.view;
    let (old, new) = (SideSet::base(at), SideSet::HEAD);
    let mut found = Growth::new();
    for (id, file) in view.sources().numbered() {
        let (project, step) = match (file.side.has(old), file.side.has(new)) {
            (true, false) => (base, -1),
            (false, true) => (view.head(), 1),
            _ => continue,
        };
        if codes.is_product(id) {
            for mark in project.record(id).iter().flat_map(|own| &own.copy_marks) {
                *found.entry(mark.hash).or_default() += step;
            }
        }
    }
    found
}

/// The hashes of the windows inside of these positions.
pub(super) fn windows(head: &Project, code: &Code, tokens: &Range<usize>) -> Vec<u64> {
    let marks: &[CopyMark] = head.record(code.file).map_or(&[], |own| &own.copy_marks);
    let first = code.number(tokens.start);
    let end = code.number((tokens.end + 1).saturating_sub(WINDOW));
    let start = marks.partition_point(|mark| mark.token < first);
    let marks = marks[start..].iter();
    let marks = marks.take_while(|mark| mark.token < end);
    marks.map(|mark| mark.hash).collect()
}

/// For each merge base, whether the copy at `place` with these windows was there.
///
/// What stands around a text decides about the windows at its ends, so a moved one can have some
/// of its own, and most have to be new.
pub(super) fn at_base(growth: &[Growth], windows: &[u64], place: &Place) -> Vec<BaseMatch> {
    let of_base = |base: &Growth| {
        let is_grown = |hash: &&u64| base.get(hash).is_some_and(|&count| count > 0);
        if windows.is_empty() {
            BaseMatch::NotKnown(place.gap(Reason::PartUnread))
        } else if windows.iter().filter(is_grown).count() * 2 > windows.len() {
            BaseMatch::NotThere
        } else {
            BaseMatch::There
        }
    };
    growth.iter().map(of_base).collect()
}
