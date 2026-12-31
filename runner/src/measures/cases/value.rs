//! Places listing several old members of a type that just grew.
mod lists;
use super::{
    Answers, BaseMatch, Choices, Finding, Gap, Key, LineRange, MeasureId, NameId, PathClass, Place,
    Project, Reason, UNIT_NAME, View, Work, syntax,
};
use crate::engine::Limits;
use crate::engine::facts::SideSet;
use crate::formats::{ContractKind, FormatKind};
pub(super) use lists::read as lists;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("reach-of-new-value");

#[derive(Clone, Copy)]
struct Member {
    key: Key,
    name: NameId,
    added: bool,
}

#[derive(Default)]
struct Index<'a> {
    words: HashMap<&'a str, Vec<Member>>,
    added: HashMap<Key, usize>,
    bases: usize,
    types: usize,
}

impl<'a> Index<'a> {
    fn build(head: &'a Project, bases: &[Project], work: &Work) -> Result<Self, Reason> {
        if bases.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let current = Choices::collect(head, work)?;
        let prior = bases
            .iter()
            .map(|p| Choices::collect(p, work))
            .collect::<Result<Vec<_>, _>>()?;
        let mut index = Self {
            bases: bases.len(),
            types: current.values.len(),
            ..Self::default()
        };
        let mut added = HashSet::new();
        // Keep the order of the declarations, including split Go constants.
        for &(key, name) in &current.order {
            work.draw(1 + bases.len() as u64)?;
            // A member inherited from any parent is not new to the change.
            if !prior.iter().all(|old| {
                old.values
                    .get(&key)
                    .is_some_and(|names| !names.contains(&name))
            }) {
                continue;
            }
            if current.ambiguous.contains(&key)
                || prior.iter().any(|old| old.ambiguous.contains(&key))
            {
                return Err(Reason::UnclearLink);
            }
            *index.added.entry(key).or_default() += 1;
            added.insert((key, name));
        }
        for &(key, name) in &current.order {
            if !index.added.contains_key(&key) {
                continue;
            }
            let member = Member {
                key,
                name,
                added: added.contains(&(key, name)),
            };
            index.words.entry(head.name(name)).or_default().push(member);
            if let Some(&literal) = current.spellings.get(&(key, name))
                && literal != name
            {
                index
                    .words
                    .entry(head.name(literal))
                    .or_default()
                    .push(member);
            }
        }
        Ok(index)
    }
}

#[derive(Default)]
struct Matches {
    old: HashSet<NameId>,
    new: HashSet<NameId>,
}

struct Search<'a, 'b, 'c> {
    index: Index<'a>,
    head: &'a Project,
    work: &'b Work,
    out: &'b mut Answers<'c>,
    remaining: usize,
}

// Budget one file of output across all readers. Allow for the fixed fields
// of a profile entry, plus the escaped path and two copies of the type name.
const ENTRY_BYTES: usize = 1024;

impl<'a> Search<'a, '_, '_> {
    fn reserve(&mut self, path: &Path, ty: &str) -> Result<(), Reason> {
        let bytes = path
            .as_os_str()
            .len()
            .saturating_add(ty.len().saturating_mul(2));
        let cost = ENTRY_BYTES.saturating_add(bytes.saturating_mul(6));
        self.remaining = self.remaining.checked_sub(cost).ok_or(Reason::TooLarge)?;
        Ok(())
    }

    fn site<'s>(
        &mut self,
        path: &std::sync::Arc<Path>,
        line: u32,
        words: impl Iterator<Item = &'s str>,
        fallback: Option<&super::Note>,
    ) -> Result<(), Reason> {
        let mut seen = BTreeMap::<Key, Matches>::new();
        for word in words {
            self.work.draw(1)?;
            let Some(members) = self.index.words.get(word) else {
                continue;
            };
            self.work.draw(members.len() as u64)?;
            for member in members {
                if seen.len() >= Limits::FILE_BYTES / ENTRY_BYTES && !seen.contains_key(&member.key)
                {
                    return Err(Reason::TooLarge);
                }
                let hits = seen.entry(member.key).or_default();
                if member.added {
                    hits.new.insert(member.name);
                } else {
                    hits.old.insert(member.name);
                }
            }
        }
        for (key, hits) in seen {
            if hits.old.len() < 2 {
                continue;
            }
            self.out.looked(ROW, 1);
            let missing = self.index.added[&key] - hits.new.len();
            if missing == 0 {
                continue;
            }
            let ty = self.head.name(key.1);
            self.reserve(path, ty)?;
            let place = Place::lines(path, LineRange::one(line)).named(ty);
            if fallback.is_some() {
                self.out.covered_by_default(ROW, place);
            } else {
                let mut hit = Finding::new(
                    place,
                    format!(
                        "This list names {} earlier values of {ty} and omits {missing} added in this change",
                        hits.old.len()
                    ),
                );
                hit.at_base = vec![BaseMatch::NotThere; self.index.bases];
                self.out.finding(ROW, hit);
            }
        }
        Ok(())
    }

    fn code(&mut self) -> Result<(), Reason> {
        let project = self.head;
        for record in project.records() {
            let file = project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?;
            if file.class != PathClass::Product {
                continue;
            }
            let notes = record.notes_of(UNIT_NAME);
            self.work.draw(1 + notes.len() as u64)?;
            let mut sites = notes
                .iter()
                .enumerate()
                .filter(|(_, n)| matches!(n.kind, syntax::DECISION | lists::LIST | lists::COMPUTED))
                .peekable();
            while let Some((at, site)) = sites.next() {
                if site.kind == lists::COMPUTED {
                    self.out
                        .unknown(ROW, Gap::file(&file.path, Reason::UnknownForm));
                    continue;
                }
                let end = sites.peek().map_or(notes.len(), |(i, _)| *i);
                let items = &notes[at + 1..end];
                let fallback = items.iter().find(|n| n.kind == syntax::DEFAULT);
                let words = items
                    .iter()
                    .filter(|n| n.kind == syntax::PATTERN)
                    .filter_map(|n| n.name.map(|name| project.name(name)));
                self.site(&file.path, site.line, words, fallback)?;
            }
        }
        Ok(())
    }

    fn paths(&mut self, formats: &crate::formats::Formats) -> Result<HashSet<&'a Path>, Reason> {
        self.work.draw(formats.gaps.len() as u64)?;
        let gaps: HashMap<_, _> = formats.gaps.iter().map(|g| (g.path.as_ref(), g)).collect();
        let mut paths = HashSet::new();
        for (id, file) in self.head.sources().numbered() {
            self.work.draw(1)?;
            if !file.side.has(SideSet::HEAD) || !file.class.may_get_finding() || file.look.is_link()
            {
                continue;
            }
            let kind = FormatKind::of(&file.path);
            if !matches!(
                kind,
                Some(
                    FormatKind::Contract
                        | FormatKind::Setting
                        | FormatKind::Sql
                        | FormatKind::Document
                )
            ) {
                continue;
            }
            if let Some(&gap) = gaps.get(file.path.as_ref()) {
                // Coverage already includes unread documents.
                if kind != Some(FormatKind::Document) {
                    self.out.unknown(ROW, gap.clone());
                }
            } else {
                paths.insert(file.path.as_ref());
                self.out.inspected(ROW, SideSet::HEAD, id);
            }
        }
        Ok(paths)
    }

    fn formats(&mut self, formats: &crate::formats::Formats) -> Result<(), Reason> {
        let paths = self.paths(formats)?;
        let eligible = |path: &Path| paths.contains(path);
        for contract in formats.contracts.iter().filter(|c| eligible(&c.path)) {
            for ty in &contract.types {
                self.work.draw(1 + ty.fields.len() as u64)?;
                // Protocol Buffers keeps the integer tag as the written type of an
                // enum member. The other readers leave that field empty.
                let members = ty
                    .fields
                    .iter()
                    .filter(|field| match contract.kind {
                        ContractKind::Protobuf => field.written.parse::<i32>().is_ok(),
                        ContractKind::GraphQl
                        | ContractKind::OpenApi
                        | ContractKind::JsonSchema => field.written.is_empty(),
                    })
                    .map(|field| field.name.as_str());
                self.site(&contract.path, ty.line, members, None)?;
            }
        }
        for statement in formats.statements.iter().filter(|f| eligible(&f.path)) {
            self.work.draw(statement.text.len() as u64)?;
            match crate::formats::membership(&statement.text) {
                Ok(groups) => {
                    for list in groups {
                        self.site(
                            &statement.path,
                            statement.lines.first,
                            list.iter().map(String::as_str),
                            None,
                        )?;
                    }
                }
                Err(why) => self.out.unknown(ROW, Gap::file(&statement.path, why)),
            }
        }
        for file in formats.settings.iter().filter(|f| eligible(&f.path)) {
            let group = |e: &crate::formats::SettingEntry| {
                e.name
                    .rsplit_once('.')
                    .is_some_and(|(_, n)| n.parse::<usize>().is_ok())
            };
            self.work.draw(file.entries.len() as u64)?;
            for items in file.entries.chunk_by(|a, b| {
                group(a)
                    && group(b)
                    && a.name.rsplit_once('.').map(|p| p.0) == b.name.rsplit_once('.').map(|p| p.0)
            }) {
                if items.len() > 1 {
                    self.site(
                        &file.path,
                        items[0].line,
                        items.iter().map(|e| e.value.reveal()),
                        None,
                    )?;
                }
            }
        }
        for doc in formats.documents.iter().filter(|f| eligible(&f.path)) {
            for para in &doc.paragraphs {
                self.work.draw(para.text.len() as u64)?;
                for sentence in para
                    .text
                    .split(['.', ';', '!', '?'])
                    .filter(|s| s.contains(','))
                {
                    let words = sentence
                        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'))
                        .filter(|w| !w.is_empty());
                    self.site(&doc.path, para.lines.first, words, None)?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = view.head();
    let work = view.work();
    let index = Index::build(head, view.bases()?, work)?;
    out.looked(ROW, index.types as u64);
    if index.added.is_empty() {
        return Ok(());
    }
    let mut search = Search {
        index,
        head,
        work,
        out,
        remaining: Limits::FILE_BYTES,
    };
    search.code()?;
    search.formats(view.formats()?)
}
