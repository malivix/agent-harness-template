//! The `BoundNames` type.

use std::collections::HashMap;

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FileId, FileRecord, Import, ImportForm, ImportKind, ItemKind, NameId, RowId, SourceLanguage,
};
use super::super::super::{Project, Work};
use super::packages::Named;
use super::rust_scopes;

/// What one name stands for in a module. In Rust a module, a function and an import can share it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Bound {
    /// A module, by its row in `FileRecord::items`.
    pub(super) module: Option<u32>,
    /// Another item.
    pub(super) is_item: bool,
    /// The first import that brings it, in `FileRecord::imports`. A `mod x;` is none.
    pub(super) import: Option<u32>,
    /// A `mod x;` makes it.
    pub(super) is_declared: bool,
    /// The `#[path]` of that `mod x;`. `Several` when two of them, for two systems, differ.
    pub(super) path: Named<NameId>,
}

impl Bound {
    fn declare(&mut self, path: Option<NameId>) {
        let own = path.map_or(Named::No, Named::One);
        self.path = if self.is_declared && self.path != own {
            Named::Several
        } else {
            own
        };
        self.is_declared = true;
    }
}

/// The names that the modules of Rust and Python bind: a file, or a module inside of a file.
///
/// The keys are texts and not `NameId`s: a path is one text in the table of names, so its parts
/// have no number of their own.
pub(super) struct BoundNames<'a> {
    names: HashMap<(FileId, u32, &'a str), Bound>,
}

impl<'a> BoundNames<'a> {
    pub(super) fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let mut own = Self {
            names: HashMap::new(),
        };
        for record in project.records() {
            let rows = record.items.len() + record.imports.len() + record.import_names.len();
            match record.language {
                SourceLanguage::Rust | SourceLanguage::Python => work.draw(rows as u64)?,
                SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::Go => {
                    continue;
                }
            }
            own.add_items(record, project);
            own.add_imports(record, project);
        }
        Ok(own)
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
            let bound = self.at(record.file, scope, project.name(item.name));
            if is_module {
                bound.module.get_or_insert(row);
            } else {
                bound.is_item = true;
            }
        }
    }

    fn add_imports(&mut self, record: &FileRecord, project: &'a Project) {
        for (row, import) in (0_u32..).zip(&record.imports) {
            if import.kind == ImportKind::Late {
                continue;
            }
            let scope = rust_scopes::of_import(record, import);
            if import.form == ImportForm::Module {
                let name = project.name(import.path);
                self.at(record.file, scope, name).declare(import.file);
                continue;
            }
            for name in import.names.of(&record.import_names) {
                let here = match project.name(name.here) {
                    "self" => last_name(project, record.language, import),
                    here => Some(here),
                };
                if let Some(here) = here {
                    self.at(record.file, scope, here).import.get_or_insert(row);
                }
            }
            if import.names.is_empty()
                && let Some(here) = import.here.map_or_else(
                    || last_name(project, record.language, import),
                    |here| Some(project.name(here)),
                )
            {
                self.at(record.file, scope, here).import.get_or_insert(row);
            }
        }
    }

    fn at(&mut self, file: FileId, scope: u32, name: &'a str) -> &mut Bound {
        self.names.entry((file, scope, plain(name))).or_default()
    }

    /// What `name` stands for in the module `scope` of `file`.
    pub(super) fn get(&self, file: FileId, scope: u32, name: &str) -> Option<Bound> {
        self.names.get(&(file, scope, name)).copied()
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
