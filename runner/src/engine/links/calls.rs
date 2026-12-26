//! Finds the item behind each call.

mod methods;

use super::super::answer::Reason;
use super::super::facts::{
    Call, CallForm, FileRecord, ItemKind, Link, NameId, ParameterKind, RowId, RowRef,
    SourceLanguage,
};
use super::super::project::workers::in_runs;
use super::super::{Grouped, Project, RowIndex, Work};
use super::items::lookup::Lookup;
use super::items::meaning::Meaning;
use super::items::place::Place;
use super::items::row_index;
use super::{CallLinks, ImportGraph, NameUses};
use methods::{Methods, keep_callable};

/// Finds the target of each call of `project`.
///
/// The path before the last name is followed from its first name on, through modules and types. On
/// a value of an unknown type every item with the last name can be the target.
///
/// A name that nobody in the project declares or imports belongs to the language. A call of a
/// variant leads to its type. No macro has an item, so each belongs to the language too.
///
/// # Errors
///
/// [`Reason::WorkLimit`] or [`Reason::Deadline`].
pub fn call_links(
    project: &Project,
    imports: &ImportGraph,
    uses: &NameUses,
    work: &Work,
) -> Result<CallLinks, Reason> {
    let calls = row_index(project, |record| record.calls.len());
    let functions = row_index(project, |record| record.functions.len());
    work.draw(u64::from(functions.len()))?;
    let methods = Methods::new(project);
    let runs = in_runs(
        (project.threads(), project.records().len()),
        work,
        Meaning::default,
        |files, meaning, part| {
            let lookup = Lookup {
                project,
                items: uses.items(),
                declarations: uses.all_declarations(),
                graph: imports,
                tables: uses.tables(),
                work: part,
            };
            let search = Search {
                methods: &methods,
                lookup,
            };
            let mut found = Found::default();
            for record in &project.records()[files] {
                search.add(record, &functions, meaning, &mut found)?;
            }
            Ok(found)
        },
    )?;
    let targets: Vec<&[Link]> = runs.iter().map(|own| &*own.targets).collect();
    let callers: Vec<&[(u32, RowRef)]> = runs.iter().map(|own| &*own.callers).collect();
    let calls_of: Vec<&[(u32, u32)]> = runs.iter().map(|own| &*own.calls_of).collect();
    let items = uses.items().clone();
    let callers = Grouped::of_runs(items.len(), &callers);
    let calls_of = Grouped::of_runs(functions.len(), &calls_of);
    Ok(CallLinks::new(
        (calls, targets.concat()),
        (items, callers),
        (functions, calls_of),
    ))
}

/// What the calls of some files gave, in the order of the files.
#[derive(Default)]
struct Found {
    targets: Vec<Link>,
    /// The number of each item that is certainly called, with the caller. Each pair once.
    callers: Vec<(u32, RowRef)>,
    /// The number of each function that calls, with the row of the call.
    calls_of: Vec<(u32, u32)>,
}

/// Where a name stands in what is called.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Path,
    Last,
}

struct Search<'a> {
    lookup: Lookup<'a>,
    methods: &'a Methods,
}

impl Search<'_> {
    fn add(
        &self,
        record: &FileRecord,
        functions: &RowIndex,
        meaning: &mut Meaning,
        into: &mut Found,
    ) -> Result<(), Reason> {
        let mut place = Place::top(record);
        let first = into.callers.len();
        for (row, call) in (0_u32..).zip(&record.calls) {
            self.lookup.draw(1 + call.callee.len() as usize)?;
            place.go_to(&self.lookup, call.function.map(RowId::row));
            let link = self.link(&place, call, meaning)?;
            into.targets.push(link);
            let caller = place.caller();
            if let Link::Certain(target) = link
                && let Some(target) = self.lookup.items.number(target)
            {
                into.callers.push((target, caller));
            }
            if let Some(number) = functions.number(caller) {
                into.calls_of.push((number, row));
            }
        }
        into.callers[first..].sort_unstable();
        // The callers of one file differ from those of all others.
        into.callers.dedup();
        Ok(())
    }

    fn link(&self, place: &Place<'_>, call: &Call, meaning: &mut Meaning) -> Result<Link, Reason> {
        let names = call.callee.of(&place.record.callee_names);
        let Some((&last, before)) = names.split_last() else {
            return Ok(Link::Missing);
        };
        match call.form {
            CallForm::Whole => {}
            CallForm::Partial => return Ok(self.anywhere(last)),
            // No item is a macro, also when it has the name of one.
            CallForm::Macro => return Ok(Link::Outside(last)),
        }
        let Some((&first, between)) = before.split_first() else {
            return self.plain(place, last, meaning);
        };
        if self.is_own(place, first) {
            let Some(own) = place.own_type().filter(|_| between.is_empty()) else {
                return Ok(self.anywhere(last));
            };
            self.methods.find(&self.lookup, own, last, meaning)?;
        } else {
            // A variable of the function: its type is not known.
            if place.makes(first) {
                return Ok(self.anywhere(last));
            }
            self.lookup.plain(place, first, names, meaning)?;
            let between = if meaning.is_whole_path { &[] } else { between };
            for &name in between {
                if !self.step(name, Part::Path, meaning)? {
                    return self.behind(names, meaning);
                }
            }
            if !self.step(last, Part::Last, meaning)? {
                return self.behind(names, meaning);
            }
        }
        keep_callable(&self.lookup, place.record.language, meaning);
        Ok(self.finish(last, meaning))
    }

    /// `f()`.
    fn plain(
        &self,
        place: &Place<'_>,
        name: NameId,
        meaning: &mut Meaning,
    ) -> Result<Link, Reason> {
        self.lookup.plain(place, name, &[], meaning)?;
        keep_callable(&self.lookup, place.record.language, meaning);
        if place.makes(name) {
            if meaning.items.is_empty() && !meaning.is_doubtful {
                return Ok(Link::Local);
            }
            meaning.is_doubtful = true;
        }
        let is_unknown = meaning.open == Some(name) && !meaning.is_doubtful;
        if is_unknown && self.declared(name).is_empty() {
            return Ok(Link::Outside(name));
        }
        Ok(self.finish(name, meaning))
    }

    /// Goes from what `meaning` holds to `name` in it. False when that is no module and no type.
    fn step(&self, name: NameId, part: Part, meaning: &mut Meaning) -> Result<bool, Reason> {
        if let (Some(file), [], false) = (meaning.module, &*meaning.items, meaning.is_doubtful) {
            self.lookup.in_module(Ok(file), name, meaning)?;
            return Ok(true);
        }
        let Some(item) = meaning.certain() else {
            return Ok(false);
        };
        match self.lookup.item(item).map(|own| own.kind) {
            Some(ItemKind::Module) => self.lookup.in_module(Err(item), name, meaning)?,
            Some(ItemKind::Type) if part == Part::Last => {
                self.methods.find(&self.lookup, item, name, meaning)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The target behind a value that is not known, or that a package brings.
    fn behind(&self, names: &[NameId], meaning: &mut Meaning) -> Result<Link, Reason> {
        let [.., of, name] = *names else {
            return Ok(Link::Missing);
        };
        match meaning.outside {
            Some(path) if meaning.items.is_empty() && meaning.module.is_none() => {
                // The project can give a method to a type of a package.
                self.methods.of_name(&self.lookup, (of, name), meaning)?;
                meaning.outside = Some(path);
                Ok(self.finish(name, meaning))
            }
            _ => Ok(self.anywhere(name)),
        }
    }

    fn finish(&self, name: NameId, meaning: &Meaning) -> Link {
        if let Some(item) = meaning
            .certain()
            .filter(|&item| !self.lookup.is_unread(item))
        {
            return Link::Certain(item);
        }
        match (&*meaning.items, meaning.outside) {
            (&[first, ..], _) => Link::Doubtful {
                first,
                count: short(meaning.items.len()),
            },
            ([], Some(path)) => Link::Outside(path),
            ([], None) => self.anywhere(meaning.open.unwrap_or(name)),
        }
    }

    /// Every item with this name.
    fn anywhere(&self, name: NameId) -> Link {
        let all = self.declared(name);
        all.first().map_or(Link::Missing, |&first| Link::Doubtful {
            first,
            count: short(all.len()),
        })
    }

    fn declared(&self, name: NameId) -> &[RowRef] {
        self.lookup.declarations.of(name.number())
    }

    /// True for `self`, `this` and the receiver of a method in Go.
    fn is_own(&self, place: &Place<'_>, name: NameId) -> bool {
        let text = || self.lookup.project.name(name);
        match place.record.language {
            SourceLanguage::Rust => matches!(text(), "self" | "Self"),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                text() == "this"
            }
            SourceLanguage::Python | SourceLanguage::Go => receiver(place) == Some(name),
        }
    }
}

fn receiver(place: &Place<'_>) -> Option<NameId> {
    let record: &FileRecord = place.record;
    let own = record.functions.get(place.function? as usize)?;
    let mut parameters = own.parameters.of(&record.parameters).iter();
    parameters
        .find(|parameter| parameter.kind == ParameterKind::Receiver)?
        .name
}

fn short(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests;
