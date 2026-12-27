//! The row `unit-missing-in-name`: a time as a bare number, and nobody says in which unit.

use std::collections::HashSet;

use super::super::word_list::{NUMBERS, words_of};
use super::contradiction::type_words;
use super::fresh::Seen;
use super::{NAME, TOLD, TOLD_MEMBER};
use crate::counted;
use crate::engine::Project;
use crate::engine::answer::LineRange;
use crate::engine::facts::{FileRecord, NameId};

/// Words for a time. The last word of a name says what it is: `timeout_count` is none.
const TIMES: &[&str] = &[
    "timeout", "delay", "interval", "duration", "ttl", "latency", "elapsed", "backoff", "cooldown",
];

/// Words that name a unit.
#[rustfmt::skip]
const UNITS: &[&str] = &[
    "ns", "nanos", "nanosecond", "nanoseconds", "us", "micros", "microsecond", "microseconds",
    "ms", "msec", "msecs", "millis", "millisecond", "milliseconds", "s", "sec", "secs", "second",
    "seconds", "min", "mins", "minute", "minutes", "hour", "hours", "day", "days", "week", "weeks",
    "tick", "ticks", "frame", "frames", "block", "blocks", "step", "steps", "epoch", "epochs",
    "cycle", "cycles", "iterations", "samples", "hops", "attempts",
];

/// Units that are words of their own as well: "tells us", "the second one", "blocks until". In a
/// text they count behind a number or a word such as `in`.
#[rustfmt::skip]
const DOUBTFUL: &[&str] = &[
    "us", "s", "min", "second", "block", "blocks", "frame", "step", "steps",
];
const BEFORE_A_UNIT: &[&str] = &["in", "of", "per"];

/// What can stand around a number and changes nothing.
const AROUND: &[&str] = &["Option", "Optional", "None", "null", "undefined"];

/// True when a comment says in which unit something is.
pub(super) fn names_a_unit(comment: &str) -> bool {
    counted::add(comment.len() as u64);
    let words = comment.split(|sign: char| !sign.is_alphanumeric());
    let mut is_sure = false;
    for word in words.filter(|word| !word.is_empty()) {
        let word = word.to_ascii_lowercase();
        // `30s` and `30 s`.
        let unit = word.trim_start_matches(|sign: char| sign.is_ascii_digit());
        is_sure |= unit.len() < word.len();
        if UNITS.contains(&unit) && (is_sure || !DOUBTFUL.contains(&unit)) {
            return true;
        }
        is_sure = unit.is_empty() || BEFORE_A_UNIT.contains(&unit);
    }
    false
}

/// The parameters and fields of a file that are a time without a unit.
pub(super) fn find(project: &Project, record: &FileRecord) -> Vec<Seen> {
    let (mut told, mut told_members) = (HashSet::new(), HashSet::new());
    for note in record.notes_of(NAME) {
        match note.kind {
            TOLD => _ = told.insert(note.value),
            TOLD_MEMBER => _ = told_members.insert(note.value),
            _ => {}
        }
    }
    let mut seen = Vec::new();
    let mut add = |lines: LineRange, name: Option<NameId>, written: Option<NameId>| {
        let Some((name, written)) = name.zip(written) else {
            return;
        };
        let (name, written) = (project.name(name), project.name(written));
        if is_time(name) && is_number(written) {
            seen.push(Seen {
                lines,
                name: name.to_owned(),
                text: format!("a time as `{written}`, and no name or comment says the unit"),
            });
        }
    };
    for (row, function) in (0..).zip(&record.functions) {
        if !told.contains(&row) {
            for own in function.parameters.of(&record.parameters) {
                add(function.lines, own.name, own.written);
            }
        }
    }
    for (row, own) in (0..).zip(&record.members) {
        if !told_members.contains(&row) {
            add(LineRange::one(own.line), Some(own.name), own.written);
        }
    }
    seen
}

fn is_time(name: &str) -> bool {
    let words: Vec<String> = words_of(name).collect();
    let is_in = |list: &[&str], word: &String| list.contains(&word.as_str());
    words.last().is_some_and(|last| is_in(TIMES, last))
        // `min_delay` is the least one.
        && !words.iter().any(|word| word != "min" && is_in(UNITS, word))
}

fn is_number(written: &str) -> bool {
    // `Timeout(u64)` in an enum is written as a tuple, and its name says a kind and no time.
    if written.starts_with('(') {
        return false;
    }
    let is_known = |word| NUMBERS.contains(&word) || AROUND.contains(&word);
    type_words(written).all(is_known) && type_words(written).any(|word| NUMBERS.contains(&word))
}
