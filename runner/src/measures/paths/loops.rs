//! Compare visible loop bounds in every readable file on both sides.
mod pattern;
use super::{Answers, LOOPS, UnitName, View};
use crate::engine::answer::{BaseMatch, Finding, LineRange, PairKind, Place, Reason};
use crate::engine::facts::{FileId, FileText, NodeKind, Note, RowRef, SourceFile};
use crate::engine::{Notes, Project, Work};
use crate::measures::comment::Comment;
use crate::measures::shape::functions::{Old, bases, old};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const NAME: UnitName = UnitName("paths");
const OPEN: u16 = 1;
const SERVICE: u16 = 2;
const BOUNDED: u16 = 3;
const SHRINKING: u16 = 4;

pub(super) fn read(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let nodes = &file.tree.nodes;
    if !nodes.iter().any(|n| n.kind == NodeKind::Loop) {
        return Ok(());
    }
    let mut marked: HashSet<_> = Comment::all(file)
        .into_iter()
        .filter(|c| {
            c.is_alone && matches!(c.text, "# harness: server loop" | "// harness: server loop")
        })
        .map(|c| c.first + 1)
        .collect();
    let functions: HashMap<_, _> = (0_u32..)
        .zip(&file.tree.functions)
        .map(|(i, f)| (f.node.index(), i))
        .collect();
    let mut left = file.text.len();
    let mut owners = Vec::new();
    let mut lines = file.tokens.line_reader();
    let mut services = HashSet::new();
    for (i, node) in nodes.iter().enumerate() {
        while owners.pop_if(|&mut (end, _)| end <= i).is_some() {}
        if let Some(&row) = functions.get(&i) {
            let first = file.tree.functions[row as usize].span.first;
            let line = lines.at(file.tokens.start[first as usize]);
            if marked.remove(&line) {
                services.insert(row);
            }
            owners.push((i + 1 + node.size as usize, row));
        }
        if node.kind != NodeKind::Loop {
            continue;
        }
        let line = lines.at(file.tokens.start[node.token as usize]);
        let owner = owners.last().map_or(u32::MAX, |&(_, row)| row);
        let service = marked.remove(&line) | services.remove(&owner);
        let (kind, key) = pattern::classify(file, i, &mut left)?;
        notes.add(
            if service { SERVICE } else { kind },
            line,
            Some(&key),
            i64::from(owner),
        )?;
    }
    Ok(())
}

#[derive(Default)]
struct History<'a> {
    top: HashMap<&'a Path, FileId>,
    remaining: HashMap<(RowRef, &'a str), usize>,
}

fn index<'a>(project: &'a Project, work: &Work) -> Result<History<'a>, Reason> {
    let mut history = History::default();
    for record in project.records() {
        let notes = record.notes_of(NAME);
        work.draw(1 + notes.len() as u64)?;
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        history.top.insert(&file.path, record.file);
        for note in notes.iter().filter(|n| n.kind == OPEN) {
            let key = identity(project, record.file, note)?;
            *history.remaining.entry(key).or_default() += 1;
        }
    }
    Ok(history)
}

fn identity<'a>(
    project: &'a Project,
    file: FileId,
    note: &Note,
) -> Result<(RowRef, &'a str), Reason> {
    let row = u32::try_from(note.value).map_err(|_bad_row| Reason::UnknownForm)?;
    let key = project.name(note.name.ok_or(Reason::UnknownForm)?);
    Ok((RowRef { file, row }, key))
}

impl<'a> History<'a> {
    fn take(&mut self, prior: &Old, key: &'a str, place: &Place) -> BaseMatch {
        match prior {
            Old::Unknown | Old::At(_, PairKind::Guessed) => {
                BaseMatch::NotKnown(place.gap(Reason::PartUnread))
            }
            Old::Absent => BaseMatch::NotThere,
            Old::At(at, _) => {
                let known = self.remaining.get_mut(&(*at, key)).is_some_and(|count| {
                    let found = *count != 0;
                    *count = count.saturating_sub(1);
                    found
                });
                BaseMatch::from(known)
            }
        }
    }

    fn prior(&self, base: &Project, i: usize, at: RowRef, file: &SourceFile) -> Old {
        if at.is_top() {
            return self
                .top
                .get(file.path.as_ref())
                .map_or(Old::Absent, |&id| Old::At(RowRef::top(id), PairKind::Same));
        }
        old(base, i, at, file)
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let earlier = bases(view)?;
    let work = view.work();
    let mut history: Vec<_> = earlier
        .iter()
        .map(|base| index(base, work))
        .collect::<Result<_, _>>()?;
    let head = view.head();
    let mut examined = 0;
    for record in head.records() {
        let file = head.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() {
            continue;
        }
        let notes = record.notes_of(NAME);
        work.draw(1 + (1 + earlier.len() as u64) * notes.len() as u64)?;
        examined += notes.len() as u64;
        for note in notes.iter().filter(|n| n.kind == OPEN) {
            let (at, key) = identity(head, record.file, note)?;
            let mut place = Place::lines(&file.path, LineRange::one(note.line));
            if let Some(f) = head.function(at) {
                place = place.named(head.name(f.name));
            }
            let mut hit = Finding::new(place, "What limits this loop? No bound was recognized.");
            for (i, side) in history.iter_mut().enumerate() {
                let prior = side.prior(&earlier[i], i, at, file);
                hit.at_base.push(side.take(&prior, key, &hit.place));
            }
            out.finding(LOOPS, hit);
        }
    }
    out.looked(LOOPS, examined);
    Ok(())
}
