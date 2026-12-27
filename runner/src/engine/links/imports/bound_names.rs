//! The `BoundNames` type.

use std::collections::HashMap;

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FileId, FileRecord, Import, ImportForm, ImportKind, ItemKind, NameId, RowId, SourceLanguage,
    Visibility,
};
use super::super::super::project::workers::in_runs;
use super::super::super::{Project, Work};
use super::packages::Named;
use super::rust_scopes;

/// What one name stands for in a module. In Rust a module, a function and an import can share it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bound {
    /// A module, by its row in `FileRecord::items`.
    pub(super) module: Option<u32>,
    /// All that has the name here.
    pub(super) kinds: Kinds,
    /// What of it code outside of the module sees.
    pub(super) handed_on: Kinds,
    /// The first import that brings it, in `FileRecord::imports`. A `mod x;` is none.
    pub(super) import: Option<u32>,
    /// The `#[path]` of that `mod x;`. `Several` when two of them, for two systems, differ.
    pub(super) path: Named<NameId>,
}

/// A set of the kinds of things that can share a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Kinds(u8);

impl Kinds {
    /// A module with its code inside of the file.
    pub(super) const INSIDE: Self = Self(1);
    /// A `mod x;`.
    pub(super) const DECLARED: Self = Self(2);
    /// A type. A path can go on behind it, as in `Color::Red`.
    pub(super) const TYPE: Self = Self(4);
    /// A function, a constant or a variable. In Rust a type can have the same name.
    pub(super) const VALUE: Self = Self(8);
    /// Whatever an import brings.
    pub(super) const IMPORT: Self = Self(16);
    pub(super) const MODULE: Self = Self::INSIDE.or(Self::DECLARED);
    pub(super) const ITEM: Self = Self::TYPE.or(Self::VALUE);
    /// What a path can go on behind, but for a module.
    pub(super) const WAY: Self = Self::TYPE.or(Self::IMPORT);
    pub(super) const NO_MODULE: Self = Self::ITEM.or(Self::IMPORT);

    pub(super) const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(super) const fn has_any(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl Bound {
    fn add(&mut self, kind: Kinds, reach: Visibility) {
        self.kinds = self.kinds.or(kind);
        if reach != Visibility::Private {
            self.handed_on = self.handed_on.or(kind);
        }
    }

    fn bring(&mut self, row: u32, reach: Visibility) {
        self.add(Kinds::IMPORT, reach);
        self.import.get_or_insert(row);
    }

    fn declare(&mut self, path: Option<NameId>) {
        let own = path.map_or(Named::No, Named::One);
        self.path = if self.kinds.has_any(Kinds::DECLARED) && self.path != own {
            Named::Several
        } else {
            own
        };
    }
}

/// The names that the modules of Rust and Python bind: a file, or a module inside of a file.
///
/// The keys are texts and not `NameId`s: a path is one text in the table of names, so its parts
/// have no number of their own.
pub(super) struct BoundNames<'a> {
    /// By the number of the file.
    files: Vec<FileBounds<'a>>,
}

impl<'a> BoundNames<'a> {
    pub(super) fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let records = project.records();
        let runs = in_runs(
            (project.threads(), records.len()),
            work,
            || (),
            |run, (), part| {
                let mut found = Vec::new();
                for record in &records[run] {
                    if let SourceLanguage::Rust | SourceLanguage::Python = record.language {
                        let names = record.imports.len() + record.import_names.len();
                        part.draw((record.items.len() + names) as u64)?;
                        found.push((record.file, FileBounds::new(record, project)));
                    }
                }
                Ok(found)
            },
        )?;
        let mut files = Vec::new();
        files.resize_with(project.sources().files.len(), FileBounds::default);
        for (file, own) in runs.into_iter().flatten() {
            if let Some(place) = files.get_mut(file.index()) {
                *place = own;
            }
        }
        Ok(Self { files })
    }

    /// The rows of the `use a::*` in the module `scope` of `file`.
    pub(super) fn stars(&self, file: FileId, scope: u32) -> &[u32] {
        let own = self.files.get(file.index());
        let stars = own.and_then(|own| own.stars.get(&scope));
        stars.map_or(&[], Vec::as_slice)
    }

    /// What `name` stands for in the module `scope` of `file`.
    pub(super) fn get(&self, file: FileId, scope: u32, name: &str) -> Option<Bound> {
        let own = self.files.get(file.index())?;
        own.names.get(&(scope, name)).copied()
    }
}

/// The names of one file.
#[derive(Default)]
struct FileBounds<'a> {
    /// By module and name.
    names: HashMap<(u32, &'a str), Bound>,
    /// The rows of `use a::*`, by module.
    stars: HashMap<u32, Vec<u32>>,
}

impl<'a> FileBounds<'a> {
    fn new(record: &FileRecord, project: &'a Project) -> Self {
        let mut own = Self::default();
        own.add_items(record, project);
        own.add_imports(record, project);
        own
    }

    fn add_items(&mut self, record: &FileRecord, project: &'a Project) {
        for (row, item) in (0_u32..).zip(&record.items) {
            let owner = item.owner.map(RowId::row);
            let around = owner.and_then(|owner| record.items.get(owner as usize));
            let is_module = item.kind == ItemKind::Module;
            // A method belongs to its type and a local item to its function. Only a module inside
            // of a function counts: `super` in it means the module around the function.
            if !is_module && around.is_some_and(|around| around.kind != ItemKind::Module) {
                continue;
            }
            let scope = rust_scopes::around(record, owner);
            let bound = self.at(scope, project.name(item.name));
            let kind = match item.kind {
                ItemKind::Module => Kinds::INSIDE,
                ItemKind::Type => Kinds::TYPE,
                ItemKind::Function | ItemKind::Constant | ItemKind::Variable => Kinds::VALUE,
            };
            bound.add(kind, item.visibility);
            if is_module {
                bound.module.get_or_insert(row);
            }
        }
    }

    fn add_imports(&mut self, record: &FileRecord, project: &'a Project) {
        for (row, import) in (0_u32..).zip(&record.imports) {
            if import.kind == ImportKind::Late {
                continue;
            }
            let scope = rust_scopes::of_import(record, import);
            let reach = if import.hands_on {
                Visibility::Package
            } else {
                Visibility::Private
            };
            if import.form == ImportForm::Module {
                let name = project.name(import.path);
                let bound = self.at(scope, name);
                bound.declare(import.file);
                bound.add(Kinds::DECLARED, reach);
                continue;
            }
            for name in import.names.of(&record.import_names) {
                let here = match project.name(name.here) {
                    "self" => last_name(project, record.language, import),
                    here => Some(here),
                };
                if here == Some("*") {
                    self.stars.entry(scope).or_default().push(row);
                } else if let Some(here) = here {
                    self.at(scope, here).bring(row, reach);
                }
            }
            if import.names.is_empty()
                && let Some(here) = import.here.map_or_else(
                    || last_name(project, record.language, import),
                    |here| Some(project.name(here)),
                )
            {
                self.at(scope, here).bring(row, reach);
            }
        }
    }

    fn at(&mut self, scope: u32, name: &'a str) -> &mut Bound {
        self.names.entry((scope, plain(name))).or_default()
    }
}

/// The name that `use a::b` brings when the reader gives no list. Python `import a.b` brings `a`,
/// which says nothing about a name of this module, so it is left out.
fn last_name<'a>(
    project: &'a Project,
    language: SourceLanguage,
    import: &Import,
) -> Option<&'a str> {
    if language != SourceLanguage::Rust {
        return None;
    }
    let path = project.name(import.path);
    path.rsplit("::").next().filter(|name| !name.is_empty())
}

/// `r#type` of Rust is the name `type`, and its file is `type.rs`.
pub(super) fn plain(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}
