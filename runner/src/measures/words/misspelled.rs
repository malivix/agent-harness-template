//! The row `spelling`: known misspellings in comments, declared names and documents.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use super::super::changed::{Pool, change_of, is_changed};
use super::super::word_list::{WordList, words_of};
use super::super::{Answers, View};
use super::fresh::{self, Seen};
use super::{MISSPELLED, NAME, SPELLING, docs};
use crate::engine::answer::{LineRange, Place, Reason};
use crate::engine::facts::{FileRecord, FileText, SideSet};
use crate::engine::{Notes, Project};
use crate::formats::Formats;

/// The list. A word that only looks wrong, such as `referer`, is not in it.
/// It is read once and not for each file.
fn list() -> Result<&'static WordList, Reason> {
    static LIST: LazyLock<Result<WordList, Reason>> =
        LazyLock::new(|| WordList::read(include_str!("misspellings.txt")));
    LIST.as_ref().map_err(|reason| *reason)
}

/// Writes down each misspelled word of a file with its line.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let list = list()?;
    let (tokens, tree) = (file.tokens, file.tree);
    let text = |token| std::str::from_utf8(tokens.text(token, file.text)).unwrap_or_default();
    let items = tree.items.iter().map(|own| own.name);
    let parameters = tree.parameters.iter().filter_map(|own| own.name);
    let declared = items.chain(parameters);
    let declared = declared.chain(tree.members.iter().map(|own| own.name));
    for token in declared {
        for word in words_of(text(token)).filter(|word| list.has(word)) {
            let line = tokens.line_of(tokens.start.get(token as usize).copied().unwrap_or(0));
            notes.add(MISSPELLED, line, Some(&word), 0)?;
        }
    }
    // A word that is a name in the code stands for that name: one from outside keeps its letters.
    let mut names = None;
    // The line behind a block of code that goes on over several comments.
    let mut open_until = None;
    for (first, comment) in docs::texts(file) {
        let mut is_code = open_until == Some(first);
        open_until = None;
        for (line, own) in (first..).zip(comment.lines()) {
            let is_fence = own.trim_start_matches(docs::is_mark).starts_with("```");
            is_code ^= is_fence;
            if is_code {
                open_until = Some(line + 1);
            }
            if is_code || is_fence {
                continue;
            }
            for word in prose(own).filter(|word| list.has(&word.to_ascii_lowercase())) {
                let known = names.get_or_insert_with(|| {
                    let all = (0..tokens.names.len()).map(|at| tokens.names.text(at, file.text));
                    all.collect::<HashSet<&[u8]>>()
                });
                if !known.contains(word.as_bytes()) {
                    notes.add(MISSPELLED, line, Some(&word.to_ascii_lowercase()), 0)?;
                }
            }
        }
    }
    Ok(())
}

/// The plain words of a line. What stands in quotes or backticks, a path, an address and a name
/// from code are left out: they are written as somebody else wants it.
fn prose(line: &str) -> impl Iterator<Item = &str> {
    let outside = docs::parts(line).step_by(2).flat_map(|part| {
        // An odd one is no quote, such as the sign for inches.
        let is_quoted = part.matches('"').count() % 2 == 0;
        part.split('"').step_by(if is_quoted { 2 } else { 1 })
    });
    outside.flat_map(str::split_whitespace).filter_map(|word| {
        let own = word.trim_matches(|sign: char| ".,;:!?()[]*#/-".contains(sign));
        let is_word = own.bytes().all(|byte| byte.is_ascii_alphabetic());
        let is_name = own.bytes().skip(1).any(|byte| byte.is_ascii_uppercase());
        (is_word && !is_name).then_some(own)
    })
}

fn seen(lines: LineRange, word: &str) -> Seen {
    Seen {
        lines,
        name: word.to_owned(),
        text: "a known misspelling".to_owned(),
    }
}

/// What was noted for a file.
pub(super) fn find(project: &Project, record: &FileRecord) -> Vec<Seen> {
    let notes = record.notes_of(NAME).iter();
    let own = notes.filter(|note| note.kind == MISSPELLED);
    let words =
        own.filter_map(|note| Some(seen(LineRange::one(note.line), project.name(note.name?))));
    words.collect()
}

/// The same in the changed documents.
pub(super) fn documents(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    if !out.is_due(SPELLING) {
        return Ok(());
    }
    let list = list()?;
    let mut pools = Vec::new();
    for (at, base) in view.base_formats()?.iter().enumerate() {
        let mut pool = Pool::new();
        for (_, one) in misspelled(view, base, SideSet::base(at), list)? {
            pool.add(one.key());
        }
        pools.push(pool);
    }
    let head = view.formats()?;
    let mut here = Vec::new();
    let documents = head.documents.iter();
    let count = documents.filter(|own| change_of(view.sources(), &own.path).is_some());
    out.looked(SPELLING, count.count() as u64);
    for (place, one) in misspelled(view, head, SideSet::HEAD, list)? {
        let path = place.path.as_deref();
        let change = path.and_then(|path| change_of(view.sources(), path));
        let is_added = change.is_none_or(|change| change.touches(one.lines));
        here.push((is_added, place, one));
    }
    fresh::settle(here, &mut pools, |finding| out.finding(SPELLING, finding));
    Ok(())
}

/// The misspelled words in the changed documents of one side.
fn misspelled(
    view: &View<'_>,
    formats: &Formats,
    side: SideSet,
    list: &WordList,
) -> Result<Vec<(Place, Seen)>, Reason> {
    let mut found = Vec::new();
    for document in &formats.documents {
        if !is_own(view, &document.path, side) {
            continue;
        }
        let headings = document.headings.iter();
        let headings = headings.map(|own| (LineRange::one(own.line), &own.text));
        let paragraphs = document.paragraphs.iter().map(|own| (own.lines, &own.text));
        for (lines, text) in headings.chain(paragraphs) {
            view.work().draw(1)?;
            let words = prose(text).map(str::to_ascii_lowercase);
            // All stand at the start of the paragraph, so a word is said once.
            let words: BTreeSet<String> = words.filter(|word| list.has(word)).collect();
            let place = Place::lines(&document.path, LineRange::one(lines.first));
            found.extend(words.iter().map(|word| (place.clone(), seen(lines, word))));
        }
    }
    Ok(found)
}

/// True for a file that the change made or replaced and that somebody of this project wrote.
fn is_own(view: &View<'_>, path: &Path, side: SideSet) -> bool {
    let files = &view.sources().files;
    let start = files.partition_point(|file| &*file.path < path);
    let same = files[start..].iter().take_while(|file| &*file.path == path);
    let mut own = same.filter(|file| file.side.has(side));
    own.any(|file| is_changed(file) && file.class.may_get_finding())
}
