//! Decisions over finite types defined by the project.
mod probe;
pub(super) mod syntax;
mod table;
mod value;

use super::{Answers, MeasureId, Unit, UnitName, View, changed};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Reason, Value};
use crate::engine::facts::{FileText, NameId, Note, PathClass, SourceLanguage};
use crate::engine::{Notes, Project, Work};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) const UNIT: Cases = Cases;
#[derive(Debug)]
pub(super) struct Cases;
const UNIT_NAME: UnitName = UnitName("cases");
const WILD: MeasureId = MeasureId("catch-all-over-closed-type");
const SILENT: MeasureId = MeasureId("silent-paths");
const ROWS: [MeasureId; 5] = [WILD, SILENT, probe::ROW, value::ROW, table::ROW];

impl Unit for Cases {
    fn name(&self) -> UnitName {
        UNIT_NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row)
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        syntax::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        if out.is_due(value::ROW)
            && let Err(why) = value::answer(view, out)
        {
            out.unknown(value::ROW, Gap::whole(why));
        }
        let decisions = [WILD, SILENT, probe::ROW];
        if decisions.iter().any(|&row| out.is_due(row))
            && let Err(why) = answer(view, out)
        {
            for row in decisions {
                if out.is_due(row) {
                    out.unknown(row, Gap::whole(why));
                }
            }
        }
        if out.is_due(table::ROW)
            && let Err(why) = table::answer(view, out)
        {
            out.unknown(table::ROW, Gap::whole(why));
        }
        Ok(())
    }
}

type Key = (SourceLanguage, NameId);

#[derive(Default)]
pub(super) struct Choices {
    values: HashMap<Key, Arc<HashSet<NameId>>>,
    order: Vec<(Key, NameId)>,
    spellings: HashMap<(Key, NameId), NameId>,
    ambiguous: HashSet<Key>,
    owners: HashMap<Key, Option<NameId>>,
}

impl Choices {
    fn collect(project: &Project, work: &Work) -> Result<Self, Reason> {
        Self::of(project, work, UNIT_NAME)
    }

    pub(super) fn domain(
        &self,
        language: SourceLanguage,
        name: NameId,
    ) -> Result<Option<&HashSet<NameId>>, Reason> {
        let key = (language, name);
        if self.ambiguous.contains(&key) {
            return Err(Reason::UnclearLink);
        }
        Ok(self.values.get(&key).map(AsRef::as_ref))
    }

    pub(super) fn of(project: &Project, work: &Work, unit: UnitName) -> Result<Self, Reason> {
        let mut choices = Self::default();
        let mut files = HashMap::new();
        for record in project.records() {
            let notes = record.notes_of(unit);
            work.draw(1 + notes.len() as u64)?;
            let mut ty = None;
            let mut last = None;
            for note in notes {
                match (note.kind, note.name) {
                    (syntax::CHOICE, Some(name)) => {
                        let key = (record.language, name);
                        let prior = files.insert(key, record.file);
                        choices.declaration(key, prior, record.file);
                        ty = Some(name);
                    }
                    (syntax::MEMBER, Some(name)) => {
                        let ty = ty.ok_or(Reason::PartUnread)?;
                        choices.member(record.language, ty, name);
                        last = Some(((record.language, ty), name));
                    }
                    (syntax::SPELLING, Some(spelling)) => {
                        choices
                            .spellings
                            .insert(last.ok_or(Reason::PartUnread)?, spelling);
                    }
                    _ => {}
                }
            }
        }
        Ok(choices)
    }

    fn declaration(
        &mut self,
        key: Key,
        prior: Option<crate::engine::facts::FileId>,
        file: crate::engine::facts::FileId,
    ) {
        if prior.is_some_and(|id| id != file || key.0 != SourceLanguage::Go) {
            self.ambiguous.insert(key);
        }
    }
    fn member(&mut self, language: SourceLanguage, ty: NameId, name: NameId) {
        if Arc::make_mut(self.values.entry((language, ty)).or_default()).insert(name) {
            self.order.push(((language, ty), name));
        }
        let owner = self.owners.entry((language, name)).or_insert(Some(ty));
        if *owner != Some(ty) {
            *owner = None;
        }
    }

    fn decide(&self, language: SourceLanguage, arms: &[Note]) -> Result<Option<Coverage>, Reason> {
        let mut named = HashSet::new();
        let mut ty = None;
        let mut default = None;
        let mut forced = true;
        let mut falls_off = false;
        for note in arms {
            match (note.kind, note.name) {
                (syntax::OWNER, Some(name)) => {
                    if ty.is_some_and(|earlier| earlier != name) {
                        return Ok(None);
                    }
                    ty = Some(name);
                }
                (syntax::PATTERN, Some(name)) => {
                    if ty.is_none() {
                        ty = self
                            .owners
                            .get(&(language, name))
                            .map(|&owner| owner.ok_or(Reason::UnclearLink))
                            .transpose()?;
                    }
                    if ty.is_none() {
                        return Ok(None);
                    }
                    named.insert(name);
                }
                (syntax::CHAIN, _) => forced = false,
                (syntax::END, _) => falls_off = true,
                (syntax::DEFAULT, _) => {
                    default = Some(note.value == syntax::EMPTY);
                    forced = note.value == syntax::NEVER;
                }
                (syntax::UNSURE, _) => return Err(Reason::UnknownForm),
                _ => {}
            }
        }
        let Some(ty) = ty else { return Ok(None) };
        if self.ambiguous.contains(&(language, ty)) {
            return Err(Reason::UnclearLink);
        }
        let Some(all) = self.values.get(&(language, ty)) else {
            return Ok(None);
        };
        if named.is_empty() || !named.is_subset(all) {
            return Ok(None);
        }
        Ok(Some(Coverage {
            ty,
            named,
            all: Arc::clone(all),
            falls_off,
            forced,
            default,
        }))
    }
}

struct Coverage {
    ty: NameId,
    named: HashSet<NameId>,
    all: Arc<HashSet<NameId>>,
    falls_off: bool,
    forced: bool,
    default: Option<bool>,
}

impl Coverage {
    fn missing(&self, row: MeasureId) -> usize {
        if row == WILD && self.default.is_some()
            || row == SILENT
                && (self.default == Some(true)
                    || (self.default.is_none() && self.falls_off && self.named.len() > 1))
        {
            self.all.len() - self.named.len()
        } else {
            0
        }
    }
}

#[derive(Hash, PartialEq, Eq)]
struct Site {
    path: Arc<Path>,
    owner: Option<NameId>,
    ty: NameId,
    language: SourceLanguage,
    occurrence: usize,
}

struct Decision {
    site: Site,
    line: u32,
    coverage: Coverage,
}

fn product(
    project: &Project,
    file: crate::engine::facts::FileId,
) -> Result<Option<&crate::engine::facts::SourceFile>, Reason> {
    let source = project.sources().file(file).ok_or(Reason::PartUnread)?;
    Ok((source.class == PathClass::Product).then_some(source))
}

fn decisions(project: &Project, work: &Work) -> Result<Vec<Decision>, Reason> {
    let choices = Choices::collect(project, work)?;
    let mut result = Vec::new();
    for record in project.records() {
        let Some(file) = product(project, record.file)? else {
            continue;
        };
        let mut counts = HashMap::<_, usize>::new();
        let notes = record.notes_of(UNIT_NAME);
        let mut decisions = notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == syntax::DECISION)
            .peekable();
        while let Some((at, note)) = decisions.next() {
            let end = decisions.peek().map_or(notes.len(), |(i, _)| *i);
            let Some(coverage) = choices.decide(record.language, &notes[at + 1..end])? else {
                continue;
            };
            let count = counts.entry((note.name, coverage.ty)).or_default();
            let site = Site {
                path: Arc::clone(&file.path),
                owner: note.name,
                ty: coverage.ty,
                language: record.language,
                occurrence: *count,
            };
            *count += 1;
            result.push(Decision {
                site,
                line: note.line,
                coverage,
            });
        }
    }
    Ok(result)
}

fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let mut bases = Vec::new();
    let mut prior_counts = Vec::new();
    for base in view.bases()? {
        let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
        let mut sites = HashMap::new();
        let old = decisions(base, work)?;
        if out.is_due(probe::ROW) {
            prior_counts.push(probe::Counts::of(view, &old)?);
        }
        for mut prior in old {
            if let Some(new) = moves.get(prior.site.path.as_ref()) {
                prior.site.path = Arc::clone(new);
            }
            sites.insert(prior.site, prior.coverage);
        }
        bases.push((sites, HashMap::<Key, HashSet<NameId>>::new()));
    }
    let head = view.head();
    let current = decisions(head, work)?;
    if out.is_due(probe::ROW) {
        probe::answer(view, out, &current, &prior_counts)?;
    }
    for row in [WILD, SILENT] {
        if !out.is_due(row) {
            continue;
        }
        out.looked(row, head.records().len() as u64);
        for decision in &current {
            work.draw(1 + bases.len() as u64)?;
            let count = decision.coverage.missing(row);
            if count == 0 {
                continue;
            }
            let site = &decision.site;
            let name = head.name(site.ty);
            let location = Place::lines(&site.path, LineRange::one(decision.line)).named(name);
            let effect = if row == SILENT {
                "return an empty answer"
            } else {
                "reach the default"
            };
            let mut hit = Finding::new(
                location,
                format!(
                    "{count} of {} values of {name} {effect}",
                    decision.coverage.all.len()
                ),
            );
            hit.sides.head = Value::count(count as u64);
            for (old, added) in &mut bases {
                let Some(previous) = old.get(site) else {
                    hit.at_base.push(BaseMatch::NotThere);
                    continue;
                };
                let now = &decision.coverage;
                work.draw((previous.named.len() + now.named.len()) as u64)?;
                let key = (site.language, site.ty);
                // Across all sites of a type compute the added members just once.
                if !added.contains_key(&key) {
                    work.draw(now.all.len() as u64)?;
                }
                let new = added
                    .entry(key)
                    .or_insert_with(|| now.all.difference(&previous.all).copied().collect());
                let retained = previous
                    .named
                    .iter()
                    .all(|n| !now.all.contains(n) || now.named.contains(n));
                let was = previous.missing(row) >= count && retained && new.is_subset(&now.named);
                hit.at_base.push(BaseMatch::from(was));
            }
            out.finding(row, hit);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
