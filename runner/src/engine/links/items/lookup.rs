//! What a name means at a place: the tables that the joins of names and of calls search.

use std::collections::HashMap;
use std::path::Path;

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FileId, FileRecord, FunctionFlags, Import, ImportForm, Item, ItemKind, MemberKind, NameId,
    RowId, RowRef, SourceLanguage, TypeForm, Visibility,
};
use super::super::super::{Grouped, Project, RowIndex, Work};
use super::super::{ImportEdge, ImportGraph};
use super::meaning::Meaning;
use super::place::Place;

/// How many items of one name in one file or package are looked at, and how many files behind one
/// import. Code that people write has fewer. Above it the name stays a doubt, so no search can
/// take more than linear time.
const MOST: usize = 32;
/// How often a name may be handed on, over all ways that it can take: `export { a } from "./b"`. A
/// circle has no end.
const HOPS: u8 = 32;
/// No row.
const NONE: u32 = u32::MAX;

/// What an import brings under a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Brings {
    /// A name of the other file.
    Name(NameId),
    /// The other file as a whole.
    Module,
    /// `import a.b` of Python brings `a`, and only the whole path is the module.
    Path,
    /// `export { a as b }` brings nothing: other files know `a` of this one as `b`.
    Own(NameId),
}

/// A name that an import makes in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Binding {
    here: NameId,
    /// Its row in `FileRecord::imports`.
    import: u32,
    /// Where its edges start in `ImportGraph::edges`.
    edges: u32,
    brings: Brings,
}

/// Names with a meaning in the language, where some file has them.
#[derive(Clone, Debug)]
struct Words {
    star: Option<NameId>,
    dot: Option<NameId>,
    default: Option<NameId>,
    import: Option<NameId>,
    equal: Option<NameId>,
}

/// What a search needs beside the declared names. It takes one pass over the project, and a sort
/// of the names that imports make in each file. The joins of names and of calls share it.
#[derive(Clone, Debug)]
pub(in crate::engine::links) struct Tables {
    /// By item: its row in `FileRecord::functions` or in `FileRecord::types`.
    inside: Vec<u32>,
    /// By file: files with one number share the names at their top.
    scopes: Vec<u32>,
    /// The variants of each type, by the number of the item, sorted.
    variants: Vec<(u32, NameId)>,
    /// By file, sorted by name.
    bindings: Vec<Binding>,
    starts: Vec<u32>,
    /// What the scripts hand out, by file, when it is little enough to be the default.
    handed_out: Grouped<u32>,
    words: Words,
}

/// The search. Each thread has its own, because of the steps.
#[derive(Clone, Copy)]
pub(in crate::engine::links) struct Lookup<'a> {
    pub(in crate::engine::links) project: &'a Project,
    pub(in crate::engine::links) items: &'a RowIndex,
    pub(in crate::engine::links) declarations: &'a Grouped<RowRef>,
    pub(in crate::engine::links) graph: &'a ImportGraph,
    pub(in crate::engine::links) tables: &'a Tables,
    pub(in crate::engine::links) work: &'a Work,
}

/// By file: the number of the folder for Go, where a package is a folder, and else of the file.
pub(super) fn scopes(project: &Project) -> Vec<u32> {
    let mut folders: HashMap<&Path, u32> = HashMap::new();
    let files = project.sources().numbered();
    let numbers = files.map(|(file, source)| {
        if source.language != Some(SourceLanguage::Go) {
            return file.0;
        }
        let folder = source.path.parent().unwrap_or(Path::new(""));
        *folders.entry(folder).or_insert(file.0)
    });
    numbers.collect()
}

/// The declared names, each with its items. Those of one scope stand together.
pub(super) fn declarations(project: &Project, scopes: &[u32]) -> Grouped<RowRef> {
    let mut records: Vec<&FileRecord> = project.records().iter().map(|record| &**record).collect();
    records.sort_by_key(|record| (scopes.get(record.file.index()), record.file));
    let mut pairs = Vec::new();
    for record in records {
        // A block of methods has the name of its type, which is declared elsewhere.
        let more = record.types.iter();
        let more = more.filter(|own| own.form == TypeForm::Extension);
        let mut more: Vec<u32> = more.map(|own| own.item).collect();
        more.sort_unstable();
        for (row, item) in (0_u32..).zip(&record.items) {
            if more.binary_search(&row).is_err() {
                let file = record.file;
                pairs.push((item.name.number(), RowRef { file, row }));
            }
        }
    }
    Grouped::new(project.names().len(), &pairs)
}

impl Tables {
    pub(super) fn new(
        project: &Project,
        graph: &ImportGraph,
        (items, scopes): (&RowIndex, Vec<u32>),
        work: &Work,
    ) -> Result<Self, Reason> {
        let files = project.sources().files.len();
        let mut own = Self {
            inside: vec![NONE; items.len() as usize],
            scopes,
            variants: Vec::new(),
            bindings: Vec::new(),
            starts: Vec::with_capacity(files + 1),
            handed_out: Grouped::new(0, &[]),
            words: Words {
                star: project.find("*"),
                dot: project.find("."),
                // Without that word in the project the default has the one of the import.
                default: project.find("default").or(project.find("import")),
                import: project.find("import"),
                equal: project.find("="),
            },
        };
        let mut handed_out = Vec::new();
        for record in project.records() {
            let rows = record.items.len() + record.functions.len() + record.members.len();
            let names = record.import_names.len() + record.exports.len();
            work.draw((rows + names + record.imports.len()) as u64)?;
            own.add_insides(items, record);
            own.add_bindings((project, graph), record);
            own.add_handed_out(record, &mut handed_out);
        }
        let last = u32::try_from(own.bindings.len()).unwrap_or(NONE);
        own.starts.resize(files + 1, last);
        own.handed_out = Grouped::new(u32::try_from(files).unwrap_or(NONE), &handed_out);
        Ok(own)
    }

    fn add_insides(&mut self, items: &RowIndex, record: &FileRecord) {
        let functions = record.functions.iter().map(|function| function.item);
        let types = record.types.iter().map(|own| own.item);
        for (row, item) in (0..).zip(functions).chain((0..).zip(types)) {
            let file = record.file;
            let number = items.number(RowRef { file, row: item });
            if let Some(own) = number.and_then(|number| self.inside.get_mut(number as usize)) {
                *own = row;
            }
        }
        for own in &record.types {
            let (file, row) = (record.file, own.item);
            let Some(number) = items.number(RowRef { file, row }) else {
                continue;
            };
            let members = own.members.of(&record.members).iter();
            let variants = members.filter(|member| member.kind == MemberKind::Variant);
            let start = self.variants.len();
            self.variants
                .extend(variants.map(|member| (number, member.name)));
            self.variants[start..].sort_unstable();
        }
    }

    fn add_handed_out(&self, record: &FileRecord, into: &mut Vec<(u32, u32)>) {
        if !is_script(record.language) || self.words.default.is_none() {
            return;
        }
        let before = into.len();
        let rows = (0_u32..).zip(&record.items);
        let public = rows.filter(|(_, item)| {
            item.owner.is_none() && item.visibility == Visibility::Public && !item.is_local
        });
        into.extend(public.map(|(row, _)| (record.file.0, row)));
        if into.len() - before > MOST {
            into.truncate(before);
        }
    }

    fn add_bindings(&mut self, (project, graph): (&Project, &ImportGraph), record: &FileRecord) {
        let start = self.bindings.len();
        let first = u32::try_from(start).unwrap_or(NONE);
        self.starts.resize(record.file.index() + 1, first);
        let all = &graph.edges;
        let mut edge = all.partition_point(|own| own.from < record.file);
        for (row, import) in (0_u32..).zip(&record.imports) {
            let place = (record.file, row);
            let before = all[edge..].iter();
            edge += before
                .take_while(|own| (own.from, own.import) < place)
                .count();
            let edges = u32::try_from(edge).unwrap_or(NONE);
            let names = import.names.of(&record.import_names);
            for name in names {
                let (here, brings) =
                    self.brought((project, record), import, (name.name, name.here));
                if let Some(here) = here {
                    self.bindings.push(Binding {
                        here,
                        import: row,
                        edges,
                        brings,
                    });
                }
            }
            if names.is_empty()
                && let Some((here, brings)) = Self::whole((project, record.language), import)
            {
                self.bindings.push(Binding {
                    here,
                    import: row,
                    edges,
                    brings,
                });
            }
        }
        self.bindings
            .extend(record.exports.iter().map(|own| Binding {
                here: own.here,
                import: NONE,
                edges: NONE,
                brings: Brings::Own(own.name),
            }));
        self.bindings[start..].sort_unstable();
    }

    /// What one name in the list of an import brings.
    fn brought(
        &self,
        (project, record): (&Project, &FileRecord),
        import: &Import,
        (name, here): (NameId, NameId),
    ) -> (Option<NameId>, Brings) {
        let is = |word: Option<NameId>| word == Some(name);
        match record.language {
            SourceLanguage::Rust if project.name(name) == "self" => {
                let here = (here != name).then_some(here);
                let last = project.name(import.path).rsplit("::").next();
                let last = last.and_then(|last| project.find(last));
                (here.or(last), Brings::Module)
            }
            SourceLanguage::Go if !is(self.words.dot) => (Some(here), Brings::Module),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript
                if is(self.words.equal) || is(self.words.star) && here != name =>
            {
                (Some(here), Brings::Module)
            }
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript
                if is(self.words.import) =>
            {
                let default = self.words.default.unwrap_or(name);
                (Some(here), Brings::Name(default))
            }
            SourceLanguage::Rust
            | SourceLanguage::Python
            | SourceLanguage::Go
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => (Some(here), Brings::Name(name)),
        }
    }

    /// What an import without a list of names brings.
    fn whole(
        (project, language): (&Project, SourceLanguage),
        import: &Import,
    ) -> Option<(NameId, Brings)> {
        if let Some(here) = import.here {
            return Some((here, Brings::Module));
        }
        let path = project.name(import.path);
        match language {
            SourceLanguage::Rust if import.form == ImportForm::Path => None,
            SourceLanguage::Rust => Some((import.path, Brings::Module)),
            SourceLanguage::Python => {
                let first = path.split('.').next()?;
                Some((project.find(first)?, Brings::Path))
            }
            SourceLanguage::Go => {
                // `example.com/a/v2` is the package `a`, as a rule.
                let mut parts = path.rsplit('/');
                let last = parts.next()?;
                let version = last.strip_prefix('v').unwrap_or("");
                let is_version =
                    !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit());
                let name = if is_version { parts.next()? } else { last };
                Some((project.find(name)?, Brings::Module))
            }
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                None
            }
        }
    }
}

impl<'a> Lookup<'a> {
    pub(in crate::engine::links) fn draw(&self, steps: usize) -> Result<(), Reason> {
        self.work.draw(steps as u64)
    }

    pub(in crate::engine::links) fn item(&self, row: RowRef) -> Option<&'a Item> {
        self.project.item(row)
    }

    /// The row of an item in `FileRecord::functions` or in `FileRecord::types`.
    pub(in crate::engine::links) fn inside(&self, item: RowRef) -> Option<u32> {
        let number = self.items.number(item)?;
        let row = self.tables.inside.get(number as usize).copied()?;
        (row != NONE).then_some(row)
    }

    /// The row of an item in `FileRecord::functions`, when it is a function.
    pub(super) fn inside_function(&self, item: RowRef) -> Option<u32> {
        let own = self.item(item)?;
        self.inside(item).filter(|_| own.kind == ItemKind::Function)
    }

    /// True for a function with a part that was not read.
    pub(in crate::engine::links) fn is_unread(&self, item: RowRef) -> bool {
        self.has_flag(item, FunctionFlags::UNREAD_PART)
    }

    pub(in crate::engine::links) fn has_flag(&self, item: RowRef, flag: FunctionFlags) -> bool {
        self.inside_function(item)
            .and_then(|row| {
                let file = item.file;
                self.project.function(RowRef { file, row })
            })
            .is_some_and(|function| function.flags.has(flag))
    }

    /// True for a type that is no value: an interface or another name for a type.
    pub(in crate::engine::links) fn is_only_type(&self, item: RowRef) -> bool {
        if self.item(item).is_none_or(|own| own.kind != ItemKind::Type) {
            return false;
        }
        let types = self.project.record(item.file).map(|record| &record.types);
        let row = self.inside(item);
        let own = types.and_then(|types| types.get(row? as usize));
        own.is_some_and(|own| matches!(own.form, TypeForm::Interface | TypeForm::Alias))
    }

    /// True when `name` is a variant of the type `item`.
    pub(in crate::engine::links) fn has_variant(&self, item: RowRef, name: NameId) -> bool {
        let number = self.items.number(item);
        number.is_some_and(|number| {
            let variants = &self.tables.variants;
            variants.binary_search(&(number, name)).is_ok()
        })
    }

    /// Adds what an import brings as `name` from the top of the file `to`, or the types there that
    /// have the variant `name`: the path of `use Color::Red` ends with its type. False when there is
    /// neither.
    fn add_named(
        &self,
        import: (FileId, u32),
        (to, name): (FileId, NameId),
        into: &mut Meaning,
    ) -> Result<bool, Reason> {
        if self.add_top(to, name, into)? {
            return Ok(true);
        }
        let record = self.project.record(import.0);
        let record = record.filter(|own| own.language == SourceLanguage::Rust);
        let own = record.and_then(|own| own.imports.get(import.1 as usize));
        let path = own.map_or("", |own| self.project.name(own.path));
        let of = path
            .rsplit("::")
            .next()
            .and_then(|of| self.project.find(of));
        let near = of.map_or(Ok(None), |of| self.near(to, of))?;
        let mut found = false;
        for &row in near.unwrap_or_default() {
            if self.has_variant(row, name) {
                into.add(row);
                found = true;
            }
        }
        Ok(found)
    }

    /// True when `file` has an item `name`.
    pub(in crate::engine::links) fn declares(
        &self,
        file: FileId,
        name: NameId,
    ) -> Result<bool, Reason> {
        Ok(self.near(file, name)?.is_none_or(|own| !own.is_empty()))
    }

    /// True when `file` has several types `name`, in modules of its own.
    pub(in crate::engine::links) fn declares_twice(
        &self,
        file: FileId,
        name: NameId,
    ) -> Result<bool, Reason> {
        let is_type = |&row: &RowRef| self.item(row).is_some_and(|own| own.kind == ItemKind::Type);
        let own = self.near(file, name)?;
        Ok(own.is_none_or(|own| own.iter().filter(|&row| is_type(row)).count() > 1))
    }

    /// True when both files share the names at their top.
    pub(in crate::engine::links) fn is_same_scope(&self, one: FileId, two: FileId) -> bool {
        self.tables.scopes.get(one.index()) == self.tables.scopes.get(two.index())
    }

    /// The items `name` in the file or, for Go, in the package of `file`. `None` for too many.
    fn near(&self, file: FileId, name: NameId) -> Result<Option<&'a [RowRef]>, Reason> {
        let all = self.declarations.of(name.number());
        if all.is_empty() {
            return Ok(Some(all));
        }
        let scope = self
            .tables
            .scopes
            .get(file.index())
            .copied()
            .unwrap_or(NONE);
        let of = |row: &RowRef| {
            self.tables
                .scopes
                .get(row.file.index())
                .copied()
                .unwrap_or(NONE)
        };
        let start = all.partition_point(|row| of(row) < scope);
        let own = &all[start..];
        let length = own.iter().take(MOST + 1).take_while(|row| of(row) == scope);
        let length = length.count();
        self.draw(length)?;
        Ok((length <= MOST).then(|| &own[..length]))
    }

    fn bindings(&self, file: FileId, name: NameId) -> &[Binding] {
        let bound = |index: usize| {
            self.tables
                .starts
                .get(index)
                .map_or(0, |&start| start as usize)
        };
        let own = &self.tables.bindings[bound(file.index())..bound(file.index() + 1)];
        let start = own.partition_point(|binding| binding.here < name);
        let end = start + own[start..].partition_point(|binding| binding.here == name);
        &own[start..end]
    }

    fn edges(&self, file: FileId, binding: Binding) -> &'a [ImportEdge] {
        let edges = self.graph.edges.get(binding.edges as usize..);
        let edges = edges.unwrap_or_default();
        let own = edges.iter().take(MOST);
        let count = own.take_while(|edge| (edge.from, edge.import) == (file, binding.import));
        &edges[..count.count()]
    }

    /// Puts what the import in this row brings as `here` into `into`. Nothing when that is no name
    /// of another file.
    pub(super) fn brought_by(
        &self,
        (file, import): (FileId, u32),
        here: NameId,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        let is_it = |own: &Binding| own.import == import && matches!(own.brings, Brings::Name(_));
        let Some(&binding) = self.bindings(file, here).iter().find(|own| is_it(own)) else {
            return Ok(());
        };
        self.follow(file, binding, (&[], &mut { HOPS }), into)
    }

    /// Adds what `file` calls `name` at its top, for an `export` without a path.
    pub(super) fn exported(
        &self,
        file: FileId,
        name: NameId,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        self.add_top(file, name, into)?;
        self.handed_on((file, name), |_| true, (&[], &mut { HOPS }), into)?;
        Ok(())
    }

    /// Puts the defaults of the files that an import leads to into `into`.
    pub(super) fn defaults(
        &self,
        file: FileId,
        import: u32,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        let Some(default) = self.tables.words.default else {
            return Ok(());
        };
        let edges = &self.graph.edges;
        let place = (file, import);
        let first = edges.partition_point(|edge| (edge.from, edge.import) < place);
        let own = edges[first..].iter().take(MOST);
        for edge in own.take_while(|edge| (edge.from, edge.import) == place) {
            for name in self.own_names(edge.to, default) {
                self.draw(1)?;
                self.exported(edge.to, name, into)?;
            }
        }
        Ok(())
    }

    fn outside(&self, file: FileId, import: u32) -> Option<NameId> {
        let outside = &self.graph.outside;
        let found = outside.binary_search_by_key(&(file, import), |own| (own.from, own.import));
        found.ok().map(|index| outside[index].path)
    }

    /// What `name` means when it stands alone at `place`. `callee` is the whole path that it
    /// starts, when it starts one.
    pub(in crate::engine::links) fn plain(
        &self,
        place: &Place<'_>,
        name: NameId,
        callee: &[NameId],
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        self.draw(1)?;
        let file = place.record.file;
        let nearest = self.add_own(place, name, into)?;
        // A function hides what stands around it, and not what it imports itself.
        let is_seen = |import: &Import| {
            let owner = import.owner.map(RowId::row);
            place.sees(owner) && place.function_depth(owner).unwrap_or(usize::MAX) <= nearest
        };
        let mut hops = HOPS;
        for &binding in self.bindings(file, name).iter().take(MOST) {
            self.draw(1)?;
            // `export { a as b }` has no import, so it is left out.
            let import = place.record.imports.get(binding.import as usize);
            if import.is_some_and(is_seen) {
                self.follow(file, binding, (callee, &mut hops), into)?;
            }
        }
        self.stars((place, name), is_seen, into)?;
        if into.is_empty() {
            into.open = Some(name);
        }
        Ok(())
    }

    /// Adds the items `name` of the file and of the functions around. Gives how far away the
    /// function is that has it, which hides all others. The largest number when none has it.
    fn add_own(
        &self,
        place: &Place<'_>,
        name: NameId,
        into: &mut Meaning,
    ) -> Result<usize, Reason> {
        let file = place.record.file;
        let Some(near) = self.near(file, name)? else {
            into.open = Some(name);
            into.is_doubtful = true;
            return Ok(usize::MAX);
        };
        let mut nearest = usize::MAX;
        for &row in near {
            let Some(item) = self.item(row) else {
                continue;
            };
            if row.file != file {
                // Code of a Go package does not see its tests.
                let is_seen = !self.is_go_test(row.file) || self.is_go_test(file);
                if item.owner.is_none() && !item.is_local && is_seen {
                    into.add(row);
                }
                continue;
            }
            let owner = item.owner.map(RowId::row);
            if let Some(depth) = place.function_depth(owner) {
                if depth < nearest {
                    into.clear();
                    nearest = depth;
                }
                if depth == nearest {
                    into.add(row);
                }
            } else if nearest == usize::MAX
                && ((owner.is_none() && item.is_local) || place.sees(owner))
            {
                // An item of a block or of a function without a name: nobody knows who sees it.
                into.is_doubtful |= item.is_local;
                // `const a = require("b")` stands for something of the other file.
                into.is_doubtful |= is_script(place.record.language)
                    && matches!(item.kind, ItemKind::Constant | ItemKind::Variable)
                    && has_import_at(place.record, item.lines.first);
                into.add(row);
            }
        }
        let is_function = |&row: &RowRef| {
            let item = self.item(row);
            item.is_some_and(|item| item.kind == ItemKind::Function)
        };
        if !is_script(place.record.language) || !into.items.iter().any(is_function) {
            return Ok(nearest);
        }
        // The method of an object looks the same, and its name hides nothing.
        for &row in near {
            let is_top = |item: &Item| item.owner.is_none() && !item.is_local;
            if self.item(row).is_some_and(is_top) {
                into.add(row);
            }
        }
        Ok(usize::MAX)
    }

    fn is_go_test(&self, file: FileId) -> bool {
        let source = self.project.sources().file(file);
        let name = source.and_then(|source| source.path.file_name()?.to_str());
        name.is_some_and(|name| name.ends_with("_test.go"))
    }

    /// Adds what the imports of all names of a file bring for `name`. When the name already stands
    /// for something, that and a star are twins.
    fn stars(
        &self,
        (place, name): (&Place<'_>, NameId),
        is_seen: impl Fn(&Import) -> bool,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        let file = place.record.file;
        // `export * from` hands names on and brings none.
        if is_script(place.record.language) {
            return Ok(());
        }
        let mut hops = HOPS;
        let is_twin = !into.is_empty();
        for word in [self.tables.words.star, self.tables.words.dot]
            .into_iter()
            .flatten()
        {
            for &binding in self.bindings(file, word).iter().take(MOST) {
                self.draw(1)?;
                let import = place.record.imports.get(binding.import as usize);
                if !import.is_some_and(&is_seen) {
                    continue;
                }
                if is_twin {
                    self.add_star((file, binding), name, &mut hops, into)?;
                    continue;
                }
                let edges = self.edges(file, binding);
                // Another package, or a file that nobody knows, can have the name too.
                into.is_doubtful |= edges.is_empty() || edges.len() == MOST;
                for edge in edges {
                    let brought = (file, binding.import);
                    self.starred(brought, (edge.to, name), &mut hops, into)?;
                }
            }
        }
        Ok(())
    }

    /// Adds what an import of all names of the file `to` brings as `name`: what the file declares,
    /// or else what it imports itself. False for nothing.
    fn starred(
        &self,
        import: (FileId, u32),
        (to, name): (FileId, NameId),
        hops: &mut u8,
        into: &mut Meaning,
    ) -> Result<bool, Reason> {
        let before = into.state();
        if self.add_named(import, (to, name), into)? {
            // Else it is a circle, or its twins are there already.
            if into.state() != before {
                self.add_twins((to, name), None, (&[], hops), into)?;
            }
            return Ok(true);
        }
        // Rust hands on only what is `pub`.
        let record = self.project.record(to);
        let is_rust = record.is_some_and(|record| record.language == SourceLanguage::Rust);
        let is_open = |own: &Binding| {
            let brings = record.and_then(|record| record.imports.get(own.import as usize));
            brings.is_some_and(|brings| brings.owner.is_none() && (brings.hands_on || !is_rust))
        };
        let mut found = self.handed_on((to, name), is_open, (&[], &mut *hops), into)?;
        if found {
            self.add_star_twins((to, name), &[None], hops, into)?;
            return Ok(true);
        }
        let Some(star) = self.tables.words.star else {
            return Ok(false);
        };
        let stars = self.bindings(to, star).iter().take(MOST);
        for &binding in stars.filter(|own| is_open(own)) {
            let edges = self.edges(to, binding);
            self.draw(1 + edges.len())?;
            for edge in edges {
                let Some(left) = hops.checked_sub(1) else {
                    into.open = Some(name);
                    into.is_doubtful = true;
                    return Ok(true);
                };
                *hops = left;
                found |= self.starred((to, binding.import), (edge.to, name), hops, into)?;
            }
        }
        into.is_doubtful |= found;
        Ok(found)
    }

    /// Adds what `file` imports under the name of an item that it declares at the same place, and
    /// that is in `into`: only one of both is there, by `try` in Python or `#[cfg]` in Rust.
    fn add_twins(
        &self,
        (file, name): (FileId, NameId),
        without: Option<Binding>,
        (callee, hops): (&[NameId], &mut u8),
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        let record = self.project.record(file);
        let near = into.items.iter().filter(|row| row.file == file);
        let near = near.filter_map(|&row| self.item(row));
        let near = near.filter(|item| item.name == name);
        let owners: Vec<_> = near.map(|item| item.owner).collect();
        let is_twin = |own: &Binding| {
            let import = record.and_then(|record| record.imports.get(own.import as usize));
            matches!(own.brings, Brings::Name(_))
                && Some(*own) != without
                && import.is_some_and(|import| owners.contains(&import.owner))
        };
        self.handed_on((file, name), is_twin, (callee, &mut *hops), into)?;
        self.add_star_twins((file, name), &owners, hops, into)
    }

    /// Adds what the imports of all names in `file` bring beside what `name` stands for there.
    /// `owners` says where that is. In a script the name of the file itself wins, and Go hands on
    /// no name.
    fn add_star_twins(
        &self,
        (file, name): (FileId, NameId),
        owners: &[Option<RowId>],
        hops: &mut u8,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        let record = self.project.record(file);
        let Some((record, star)) = record.zip(self.tables.words.star) else {
            return Ok(());
        };
        if !matches!(
            record.language,
            SourceLanguage::Python | SourceLanguage::Rust
        ) {
            return Ok(());
        }
        for &binding in self.bindings(file, star).iter().take(MOST) {
            let import = record.imports.get(binding.import as usize);
            if import.is_some_and(|import| owners.contains(&import.owner)) {
                self.add_star((file, binding), name, hops, into)?;
            }
        }
        Ok(())
    }

    /// Adds what one import of all names brings as `name`, which already stands for something.
    /// Only something new is a doubt. Rust takes the item before the star, but `#[cfg]` can take
    /// the item away, and no fact says where one stands.
    fn add_star(
        &self,
        (file, binding): (FileId, Binding),
        name: NameId,
        hops: &mut u8,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        let edges = self.edges(file, binding);
        self.draw(1 + edges.len())?;
        let (before, was_doubtful) = (into.state(), into.is_doubtful);
        for edge in edges {
            let Some(left) = hops.checked_sub(1) else {
                into.open = Some(name);
                break;
            };
            *hops = left;
            self.starred((file, binding.import), (edge.to, name), hops, into)?;
        }
        let is_unknown = edges.is_empty() && self.outside(file, binding.import).is_none();
        if is_unknown || edges.len() == MOST {
            into.open = Some(name);
        }
        into.is_doubtful = was_doubtful || into.state() != before;
        Ok(())
    }

    /// Adds the items `name` at the top of `file`. False when there is none.
    fn add_top(&self, file: FileId, name: NameId, into: &mut Meaning) -> Result<bool, Reason> {
        let Some(near) = self.near(file, name)? else {
            into.open = Some(name);
            into.is_doubtful = true;
            return Ok(true);
        };
        let mut found = false;
        for &row in near {
            let Some(item) = self.item(row) else {
                continue;
            };
            let owner = item.owner.map(|owner| RowRef {
                row: owner.row(),
                ..row
            });
            let owner = owner.and_then(|owner| self.item(owner));
            let is_top = owner.is_none_or(|owner| owner.kind == ItemKind::Module);
            if is_top && !item.is_local && !self.is_go_test(row.file) {
                into.add(row);
                found = true;
            }
        }
        Ok(found)
    }

    /// The names in `file` of what other files know as `name`. There can be several, because each
    /// `declare module` of a file has a default.
    fn own_names(&self, file: FileId, name: NameId) -> impl Iterator<Item = NameId> {
        // `export = a` is the default too.
        let whole = self.tables.words.equal;
        let whole = whole.filter(|_| self.tables.words.default == Some(name));
        let bindings = [Some(name), whole].into_iter().flatten();
        let bindings = bindings.flat_map(move |known| self.bindings(file, known));
        let mut own = bindings.filter_map(|binding| match binding.brings {
            Brings::Own(own) => Some(own),
            Brings::Name(_) | Brings::Module | Brings::Path => None,
        });
        let first = own.next().unwrap_or(name);
        std::iter::once(first).chain(own.take(MOST))
    }

    /// Adds what the imports of `file` hand on as `name`. False when they hand on nothing. `of`
    /// says which ones count.
    fn handed_on(
        &self,
        (file, name): (FileId, NameId),
        of: impl Fn(&Binding) -> bool,
        (callee, hops): (&[NameId], &mut u8),
        into: &mut Meaning,
    ) -> Result<bool, Reason> {
        let own = self.bindings(file, name).iter().take(MOST);
        let mut found = false;
        for &binding in own.filter(|own| !matches!(own.brings, Brings::Own(_)) && of(own)) {
            into.is_doubtful = true;
            found = true;
            let Some(left) = hops.checked_sub(1) else {
                into.open = Some(name);
                break;
            };
            *hops = left;
            self.follow(file, binding, (callee, &mut *hops), into)?;
        }
        Ok(found)
    }

    /// Adds what an import of `file` brings.
    fn follow(
        &self,
        file: FileId,
        binding: Binding,
        (callee, hops): (&[NameId], &mut u8),
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        let edges = self.edges(file, binding);
        self.draw(1 + edges.len())?;
        let name = match binding.brings {
            Brings::Name(name) => name,
            // Only another file asks for it, and `follow` answers that before it comes here.
            Brings::Own(name) => {
                into.open = Some(name);
                into.is_doubtful = true;
                return Ok(());
            }
            Brings::Module | Brings::Path => {
                let is_whole = binding.brings == Brings::Module
                    || self.is_path_of(file, binding.import, callee);
                match edges {
                    [first, rest @ ..]
                        if is_whole
                            && rest
                                .iter()
                                .all(|edge| self.is_same_scope(edge.to, first.to)) =>
                    {
                        into.add_module(first.to);
                        into.is_whole_path = binding.brings == Brings::Path;
                    }
                    _ => self.add_unknown(file, binding, binding.here, into),
                }
                return Ok(());
            }
        };
        if edges.is_empty() {
            self.add_unknown(file, binding, name, into);
            return Ok(());
        }
        // There can be more files than were looked at.
        into.is_doubtful |= edges.len() == MOST;
        let mut found = false;
        for edge in edges {
            for own in self.own_names(edge.to, name) {
                found |= self.add_named((file, binding.import), (edge.to, own), into)?;
            }
        }
        if found {
            for edge in edges {
                let without = (edge.to == file).then_some(binding);
                for own in self.own_names(edge.to, name) {
                    self.add_twins((edge.to, own), without, (callee, &mut *hops), into)?;
                }
            }
            return Ok(());
        }
        let module = edges.iter().find(|edge| self.is_module(edge.to, name));
        if let Some(module) = module {
            into.add_module(module.to);
        }
        let was_doubtful = into.is_doubtful;
        // The other file has it from somewhere else. A module can have the name of what it holds:
        // `mod sleep; pub use sleep::sleep;`.
        let is_other = |to: FileId, own: &Binding| {
            let is_beside =
                |edge: &ImportEdge| edge.to != to && matches!(own.brings, Brings::Name(_));
            (to != file || *own != binding) && module.is_none_or(is_beside)
        };
        let mut is_handed_on = module.is_some();
        for edge in edges {
            for own in self.own_names(edge.to, name) {
                let of = |other: &Binding| is_other(edge.to, other);
                is_handed_on |= self.handed_on((edge.to, own), of, (callee, &mut *hops), into)?;
            }
        }
        if is_handed_on {
            for edge in edges {
                self.add_star_twins((edge.to, name), &[None], hops, into)?;
            }
            // A module beside it can have it too: `from . import a`.
            let is_same = module.is_some_and(|edge| into.is_only(edge.to));
            into.is_doubtful &= was_doubtful || !is_same;
            return Ok(());
        }
        into.is_doubtful = true;
        if Some(name) == self.tables.words.default {
            self.add_handed_out(edges, into);
        }
        into.open = Some(name);
        Ok(())
    }

    /// Adds what the files hand out, for a default that none of them names.
    fn add_handed_out(&self, edges: &[ImportEdge], into: &mut Meaning) {
        for edge in edges {
            let rows = self.tables.handed_out.of(edge.to.0).iter();
            rows.for_each(|&row| {
                into.add(RowRef { file: edge.to, row });
            });
        }
    }

    fn add_unknown(&self, file: FileId, binding: Binding, name: NameId, into: &mut Meaning) {
        into.outside = self.outside(file, binding.import);
        if into.outside.is_none() {
            into.open = Some(name);
            into.is_doubtful = true;
        }
    }

    /// True when all but the last name of `callee` are the path of the import.
    fn is_path_of(&self, file: FileId, import: u32, callee: &[NameId]) -> bool {
        let record = self.project.record(file);
        let import = record.and_then(|record| record.imports.get(import as usize));
        let path = import.map_or("", |import| self.project.name(import.path));
        let names = callee.split_last().map_or(&[][..], |(_, names)| names);
        let names = names.iter().map(|&name| self.project.name(name));
        names.eq(path.split('.'))
    }

    /// True when `file` is the module `name`, by its name or by that of its folder.
    fn is_module(&self, file: FileId, name: NameId) -> bool {
        let Some(source) = self.project.sources().file(file) else {
            return false;
        };
        let stem = source.path.file_stem().and_then(|stem| stem.to_str());
        let stem = match stem {
            Some("mod" | "__init__") => source.path.parent().and_then(Path::file_name),
            _ => source.path.file_stem(),
        };
        let name = self.project.name(name);
        stem.is_some_and(|stem| stem == name.strip_prefix("r#").unwrap_or(name))
    }

    /// What `name` means behind a module: a file, or the item of a module inside of a file.
    pub(in crate::engine::links) fn in_module(
        &self,
        module: Result<FileId, RowRef>,
        name: NameId,
        into: &mut Meaning,
    ) -> Result<(), Reason> {
        into.clear();
        let mut hops = HOPS;
        match module {
            Ok(file) => {
                let mut found = false;
                for own in self.own_names(file, name) {
                    found |= self.add_top(file, own, into)?;
                }
                for own in self.own_names(file, name) {
                    if found {
                        self.add_twins((file, own), None, (&[], &mut hops), into)?;
                    } else {
                        self.handed_on((file, own), |_| true, (&[], &mut hops), into)?;
                        self.add_star_twins((file, own), &[None], &mut hops, into)?;
                    }
                }
            }
            Err(module) => {
                for &row in self.near(module.file, name)?.unwrap_or_default() {
                    let owner = self.item(row).and_then(|item| item.owner);
                    if owner.map(RowId::row) == Some(module.row) {
                        into.add(row);
                    }
                }
                self.add_twins((module.file, name), None, (&[], &mut hops), into)?;
            }
        }
        if into.is_empty() {
            into.open = Some(name);
            into.is_doubtful = true;
        }
        Ok(())
    }
}

pub(in crate::engine::links) fn is_script(language: SourceLanguage) -> bool {
    match language {
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => true,
        SourceLanguage::Rust | SourceLanguage::Python | SourceLanguage::Go => false,
    }
}

fn has_import_at(record: &FileRecord, line: u32) -> bool {
    let imports = &record.imports;
    imports
        .binary_search_by_key(&line, |import| import.line)
        .is_ok()
}
