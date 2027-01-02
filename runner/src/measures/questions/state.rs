//! Edits that can leave a value behind between calls.
use super::{Answers, Finding, Place, Prompts, Reason, STATE, View};
use crate::engine::answer::{BaseMatch, LineRange};
use crate::engine::facts::{FileId, FunctionFlags, Link, NameId, PathClass, RowRef};
use crate::measures::changed::{change_of, changed};
use crate::measures::data_flow::state::{Writers, bindings, shared};
use std::collections::{HashMap, HashSet};

pub(super) const TEST: u16 = 70;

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
        files.insert(record.file, (change, names));
    }
    out.looked(STATE, 0);
    for f in head.kept(work)? {
        let Some((change, names)) = files.get(&f.row.file) else {
            continue;
        };
        let function = head.function(f.row).ok_or(Reason::PartUnread)?;
        let item = head
            .record(f.row.file)
            .and_then(|r| r.items.get(function.item as usize))
            .ok_or(Reason::PartUnread)?;
        if item.is_local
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
            prompts.add(STATE, hit);
        }
    }
    Ok(())
}

/// A passing test elsewhere in the file gives no evidence about this writer.
pub(super) fn supports(
    view: &View<'_>,
    file: FileId,
    line: u32,
    place: &Place,
) -> Result<(), Reason> {
    let head = view.head();
    let tests = head.record(file).ok_or(Reason::NoReview)?;
    let work = view.work();
    work.draw((tests.notes.len() + tests.calls.len()) as u64)?;
    let mut cases = tests
        .notes_of(super::NAME)
        .iter()
        .filter(|n| n.kind == TEST && n.line == line);
    let case = cases.next().ok_or(Reason::NoReview)?;
    if cases.next().is_some() || !tests.gaps.is_empty() {
        return Err(Reason::NoReview);
    }
    let path = place.path.as_deref().ok_or(Reason::NoReview)?;
    let changed = place.lines.ok_or(Reason::NoReview)?;
    let links = head.links(work)?;
    for (row, call) in (0u32..).zip(&tests.calls) {
        if call.line < line || i64::from(call.line) > case.value {
            continue;
        }
        let Link::Certain(target) = links.target(RowRef { file, row }) else {
            continue;
        };
        let Some(source) = view.sources().file(target.file) else {
            continue;
        };
        if source.path.as_ref() != path {
            continue;
        }
        let record = head.record(target.file).ok_or(Reason::NoReview)?;
        work.draw(record.functions.len() as u64)?;
        if record
            .functions
            .iter()
            .any(|f| f.item == target.row && f.lines.touches(changed))
        {
            return Ok(());
        }
    }
    Err(Reason::NoReview)
}
