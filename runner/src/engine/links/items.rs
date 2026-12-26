//! Joins declared names with their uses.

pub(super) mod lookup;
pub(super) mod meaning;
mod new_names;
pub(super) mod place;

use std::sync::Arc;

use super::super::answer::Reason;
use super::super::facts::{
    FileId, FileRecord, Keyword, Link, NameFlags, NameId, PathClass, RowId, RowRef, SourceLanguage,
    TypeForm,
};
use super::super::project::workers::in_runs;
use super::super::{BitSet, Grouped, Project, RowIndex, Work};
use super::{ImportGraph, NameUses};
use lookup::{Lookup, Tables, declarations, is_script, scopes};
use meaning::Meaning;
use new_names::NewNames;
use place::Place;

/// Finds the users of each item of `project`.
///
/// A name that stands alone is looked up by the rules of the language: the functions around, the
/// file, its imports, and for Go the package. One that stands behind a dot, or that leads nowhere,
/// can mean every item with that name. So it is a doubtful use of all of them.
///
/// # Errors
///
/// [`Reason::WorkLimit`] or [`Reason::Deadline`].
pub fn name_uses(
    project: &Project,
    imports: &ImportGraph,
    work: &Work,
) -> Result<NameUses, Reason> {
    let items = row_index(project, |record| record.items.len());
    work.draw(u64::from(items.len()))?;
    let scopes = scopes(project);
    let declarations = declarations(project, &scopes);
    let tables = Tables::new(project, imports, (&items, scopes), work)?;
    let words = words(project);
    let new_names = NewNames::new(&Lookup {
        project,
        items: &items,
        declarations: &declarations,
        graph: imports,
        tables: &tables,
        work,
    })?;
    let runs = in_runs(
        (project.threads(), project.records().len()),
        work,
        || vec![None; project.names().len() as usize],
        |files, last, part| {
            let lookup = Lookup {
                project,
                items: &items,
                declarations: &declarations,
                graph: imports,
                tables: &tables,
                work: part,
            };
            let mut search = Search {
                new_names: &new_names,
                words: &words,
                last,
                found: Found::default(),
                lookup,
            };
            search.run(&project.records()[files])?;
            Ok(search.found)
        },
    )?;
    let users = [
        grouped(items.len(), &runs, |own| &own.certain),
        grouped(items.len(), &runs, |own| &own.doubtful),
        grouped(declarations.len(), &runs, |own| &own.by_name),
    ];
    let mut extended: Vec<_> = runs.into_iter().flat_map(|own| own.extended).collect();
    extended.sort_unstable_by_key(|(block, _)| *block);
    let names = project.records().iter().flat_map(|record| &record.items);
    let groups: Vec<u32> = names.map(|item| new_names.of(item.name)).collect();
    Ok(NameUses::new(
        declarations,
        (items, groups, new_names.of_items),
        users,
        tables,
        extended,
    ))
}

/// Joins the lists that the threads made.
fn grouped(count: u32, runs: &[Found], list: fn(&Found) -> &Users) -> Grouped<RowRef> {
    let runs: Vec<&[(u32, RowRef)]> = runs.iter().map(|own| list(own).as_slice()).collect();
    Grouped::of_runs(count, &runs)
}

/// Numbers the rows of one list. `count` says how many a record has.
pub(super) fn row_index(project: &Project, count: fn(&FileRecord) -> usize) -> RowIndex {
    let files = project.sources().numbered();
    RowIndex::new(files.map(|(file, _)| project.record(file).map_or(0, count)))
}

/// A function, or the top of its file.
fn top_or(file: FileId, function: Option<RowId>) -> RowRef {
    let row = function.map(RowId::row);
    row.map_or(RowRef::top(file), |row| RowRef { file, row })
}

/// Pairs of an item or a name and a function that uses it.
type Users = Vec<(u32, RowRef)>;

/// What the names of some files gave, in the order of the files.
#[derive(Default)]
struct Found {
    certain: Users,
    doubtful: Users,
    by_name: Users,
    /// The type that each block of methods is for.
    extended: Vec<(RowRef, Link)>,
}

struct Search<'a> {
    lookup: Lookup<'a>,
    new_names: &'a NewNames,
    /// The keywords of scripts. One behind a dot, as in `a.catch()`, is a name, and only its call
    /// tells of it.
    words: &'a BitSet,
    /// By group of names: the last function in `Found::by_name`.
    last: &'a mut [Option<RowRef>],
    found: Found,
}

/// The numbers of the keywords of scripts.
fn words(project: &Project) -> BitSet {
    let mut found = BitSet::with_room(project.names().len());
    for keyword in Keyword::ALL {
        let text = keyword.text();
        if Keyword::read(SourceLanguage::TypeScript, text.as_bytes()).is_some()
            && let Some(name) = project.find(text)
        {
            found.insert(name.number());
        }
    }
    found
}

impl Search<'_> {
    fn run(&mut self, records: &[Arc<FileRecord>]) -> Result<(), Reason> {
        let mut meaning = Meaning::default();
        for record in records {
            let mut place = Place::top(record);
            let file = record.file;
            self.add_extended(&place, &mut meaning)?;
            self.lookup.draw(record.name_uses.len())?;
            for usage in &record.name_uses {
                let (name, flags) = (usage.name(), usage.flags());
                let user = top_or(file, usage.function());
                if flags.has(NameFlags::KEY) {
                    self.add_by_name(name, user);
                }
                if !flags.has(NameFlags::PLAIN) {
                    continue;
                }
                place.go_to(&self.lookup, usage.function().map(RowId::row));
                self.lookup.plain(&place, name, &[], &mut meaning)?;
                self.add(&place, (name, flags), user, &meaning);
            }
            self.lookup.draw(record.text_uses.len())?;
            for usage in &record.text_uses {
                self.add_by_name(usage.name(), top_or(file, usage.function()));
            }
            self.add_fixtures(record)?;
            if !is_script(record.language) {
                continue;
            }
            self.add_defaults(&mut place, &mut meaning)?;
            self.lookup.draw(record.calls.len())?;
            for call in &record.calls {
                let name = call.callee.of(&record.callee_names).last();
                if let Some(&name) = name.filter(|name| self.words.contains(name.number())) {
                    self.add_by_name(name, top_or(file, call.function));
                }
            }
        }
        Ok(())
    }

    /// A test in Python gets the fixture with the name of its parameter, and every test one with
    /// `autouse`. A fixture stands behind the call that marks it.
    fn add_fixtures(&mut self, record: &FileRecord) -> Result<(), Reason> {
        let source = self.lookup.project.sources().file(record.file);
        let is_test = source.is_some_and(|source| source.class == PathClass::Test);
        if record.language != SourceLanguage::Python || !is_test {
            return Ok(());
        }
        self.lookup.draw(record.parameters.len())?;
        for (row, function) in (0..).zip(&record.functions) {
            let file = record.file;
            let parameters = function.parameters.of(&record.parameters).iter();
            for name in parameters.filter_map(|own| own.name) {
                self.add_by_name(name, RowRef { file, row });
            }
        }
        let Some(every) = self.lookup.project.find("autouse") else {
            return Ok(());
        };
        self.lookup.draw(record.arguments.len())?;
        for call in &record.calls {
            let mut arguments = call.arguments.of(&record.arguments).iter();
            if !arguments.any(|own| own.name == Some(every)) {
                continue;
            }
            let items = &record.items;
            let next = items.partition_point(|item| item.lines.first <= call.line);
            if let Some(fixture) = items.get(next) {
                self.add_by_name(fixture.name, top_or(record.file, call.function));
            }
        }
        Ok(())
    }

    /// `lazy(() => import("./a"))` gets the default without its name.
    fn add_defaults(&mut self, place: &mut Place<'_>, meaning: &mut Meaning) -> Result<(), Reason> {
        let record = place.record;
        let imports = (0..).zip(&record.imports);
        for (number, import) in imports.filter(|(_, own)| own.names.is_empty()) {
            self.lookup.defaults(record.file, number, meaning)?;
            let around = import.owner.and_then(|owner| {
                let (file, row) = (record.file, owner.row());
                self.lookup.inside_function(RowRef { file, row })
            });
            self.add_doubtful(meaning, top_or(record.file, around.map(RowId::new)));
        }
        Ok(())
    }

    fn add_doubtful(&mut self, meaning: &Meaning, user: RowRef) {
        let items = meaning.items.iter();
        let numbers = items.filter_map(|&item| self.lookup.items.number(item));
        self.found
            .doubtful
            .extend(numbers.map(|number| (number, user)));
    }

    fn add_extended(&mut self, top: &Place<'_>, meaning: &mut Meaning) -> Result<(), Reason> {
        let record = top.record;
        self.lookup.draw(record.types.len())?;
        let blocks = record.types.iter();
        for own in blocks.filter(|own| own.form == TypeForm::Extension) {
            let block = RowRef {
                file: record.file,
                row: own.item,
            };
            let Some(item) = self.lookup.item(block) else {
                continue;
            };
            self.lookup.plain(top, item.name, &[], meaning)?;
            let link = match (meaning.certain(), &*meaning.items, meaning.outside) {
                (Some(only), _, _) => Link::Certain(only),
                (None, &[first, ..], _) => Link::Doubtful {
                    first,
                    count: u16::try_from(meaning.items.len()).unwrap_or(u16::MAX),
                },
                (None, [], Some(path)) => Link::Outside(path),
                (None, [], None) => Link::Missing,
            };
            self.found.extended.push((block, link));
        }
        Ok(())
    }

    fn add(
        &mut self,
        place: &Place<'_>,
        (name, flags): (NameId, NameFlags),
        user: RowRef,
        meaning: &Meaning,
    ) {
        let items = &self.lookup.items;
        let is_alone = flags == NameFlags::PLAIN && !meaning.items.is_empty();
        let certain = meaning
            .certain()
            .filter(|&item| is_alone && !self.lookup.is_unread(item) && !place.makes(name));
        match certain.and_then(|item| items.number(item)) {
            Some(number) => self.found.certain.push((number, user)),
            None => self.add_doubtful(meaning, user),
        }
        if let Some(open) = meaning.open {
            self.add_by_name(open, user);
        }
    }

    /// Adds a use of every item with this name. [`NameUses::users`] asks for the other names of an
    /// item.
    fn add_by_name(&mut self, name: NameId, user: RowRef) {
        let is_declared = !self.lookup.declarations.of(name.number()).is_empty();
        let group = self.new_names.of(name);
        if !is_declared && !self.new_names.is_given(group) {
            return;
        }
        if let Some(last) = self.last.get_mut(group as usize)
            && last.replace(user) != Some(user)
        {
            self.found.by_name.push((group, user));
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
