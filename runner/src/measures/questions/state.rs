//! Edits that can leave a value behind between calls.
use super::{Answers, Finding, Place, Prompts, Reason, STATE, View};
use crate::engine::answer::{BaseMatch, LineRange};
use crate::engine::facts::{
    FileId, FunctionFlags, Link, NameId, PathClass, RowRef, SourceLanguage,
};
use crate::measures::changed::{change_of, changed};
use crate::measures::data_flow::state::{Writers, bindings, shared};
use std::collections::{HashMap, HashSet};

pub(super) const TEST: u16 = 110;
pub(super) const TEST_CALL: u16 = 111;

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    prompts: &mut Prompts,
) -> Result<(), Reason> {
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    view.change()?;
    let head = view.head();
    let work = view.work();
    let writers = Writers::new(head, work)?;
    let mut files = HashMap::new();
    for (file, record) in changed(view, head) {
        if file.class != PathClass::Product {
            continue;
        }
        if file.hidden || !record.gaps.is_empty() {
            out.unknown(STATE, Place::project().gap(Reason::PartUnread));
            continue;
        }
        let Some(change) = change_of(view.sources(), &file.path) else {
            continue;
        };
        work.draw(1 + record.items.len() as u64)?;
        let names: HashSet<_> = bindings(record)
            .filter(|item| shared(head, record.language, item))
            .map(|item| item.name)
            .collect();
        files.insert(record.file, (change, names, record.language));
    }
    out.looked(STATE, 0);
    for f in head.kept(work)? {
        let Some((change, names, language)) = files.get(&f.row.file) else {
            continue;
        };
        let function = head.function(f.row).ok_or(Reason::PartUnread)?;
        let writer = RowRef {
            file: f.row.file,
            row: function.item,
        };
        let item = head.item(writer).ok_or(Reason::PartUnread)?;
        if item.is_local
            || (*language == SourceLanguage::Go
                && function.owner.is_none()
                && head.name(function.name) == "init")
            || function.flags.has(FunctionFlags::TEST)
            || !change.touches(function.lines)
        {
            continue;
        }
        out.looked(STATE, 1);
        let mut lines = f.tokens.line_reader();
        let mut asked = HashSet::new();
        for (at, assigned, captured) in writers.sites::<true>(head, f, work)? {
            let start = f.tokens.start[at as usize];
            let line = LineRange::one(f.first_line - 1 + lines.at(start));
            if !change.touches(line) {
                continue;
            }
            let name = NameId::new(f.tokens.value[at as usize]);
            let place = Place::lines(&change.path, line).named(head.name(name));
            if !captured && !names.contains(&name) {
                if assigned {
                    out.unknown(STATE, place.gap(Reason::UnclearLink));
                }
                continue;
            }
            if !asked.insert((name, captured)) {
                continue;
            }
            let binding = if captured { "captured" } else { "shared" };
            let text = format!(
                "{} writes the {binding} value {}. Do repeated or concurrent calls behave like isolated calls?",
                head.name(function.name),
                head.name(name)
            );
            let mut hit = Finding::new(place, text);
            hit.at_base.push(BaseMatch::NotThere);
            prompts.add(STATE, hit, Some(writer));
        }
    }
    Ok(())
}

/// A passing test elsewhere in the file gives no evidence about this writer.
pub(super) fn supports(
    view: &View<'_>,
    file: FileId,
    line: u32,
    writer: RowRef,
) -> Result<(), Reason> {
    let head = view.head();
    let tests = head.record(file).ok_or(Reason::NoReview)?;
    let work = view.work();
    work.draw((tests.notes.len() + tests.calls.len()) as u64)?;
    let mut cases = tests
        .notes_of(super::NAME)
        .iter()
        .filter(|n| n.kind == TEST && n.line == line);
    cases.next().ok_or(Reason::NoReview)?;
    if cases.next().is_some() || !tests.gaps.is_empty() {
        return Err(Reason::NoReview);
    }
    let links = head.links(work)?;
    for note in tests.notes_of(super::NAME) {
        if note.kind == TEST_CALL && note.line == line {
            let row = u32::try_from(note.value).map_err(|_error| Reason::PartUnread)?;
            if links.target(RowRef { file, row }) == Link::Certain(writer) {
                return Ok(());
            }
        }
    }
    Err(Reason::NoReview)
}
