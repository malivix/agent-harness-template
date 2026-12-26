//! Imports of Rust.

use super::super::super::ProjectSettings;
use super::super::super::answer::Reason;
use super::super::super::facts::{FileId, FileRecord, Import, ImportForm, NameId, RowId};
use super::bound_names::plain;
use super::packages::{Family, Named};
use super::rust_crates::RustCrates;
use super::rust_module::{Holder, Module, stem};
use super::rust_scopes::{TOP, around, of_import};
use super::{EDGE_STEPS, Found, Tables};

/// How many other imports one path may lead through: `use a::b; use b::c; use c::D;`. Code that
/// people write has one or two, and a circle has no end.
const HOPS: u8 = 8;

/// The names in a path that stand for the module itself or for all in it.
fn is_name(part: &&str) -> bool {
    !matches!(*part, "" | "self" | "*")
}

/// The search for the file behind a `use`.
///
/// A `use` names modules and at its end maybe an item, and it does not say where the item begins.
/// So a path is followed as long as modules are there, and the last one found holds the item. When
/// that module only hands the item on, the edge still ends there: the next edge says `hands_on`.
pub(super) struct Rust<'a> {
    tables: &'a Tables<'a>,
    crates: RustCrates<'a>,
    /// For each folder, the nearest one from it upwards where a crate starts.
    homes: Vec<Option<u32>>,
}

/// One import with its place.
#[derive(Clone, Copy)]
struct Use<'r> {
    record: &'r FileRecord,
    row: u32,
    /// The module inside of the file, or `TOP`.
    scope: u32,
    hops: u8,
}

/// A path without its `super`s.
#[derive(Clone, Copy)]
struct UsePath<'p> {
    level: u16,
    parts: &'p [&'p str],
}

impl<'a> Rust<'a> {
    pub(super) fn new(tables: &'a Tables<'a>, settings: &ProjectSettings) -> Self {
        let crates = RustCrates::new(tables, settings);
        let mut homes: Vec<Option<u32>> = Vec::with_capacity(tables.places.len());
        // Folders above come first, so each one asks only the one above it.
        for folder in 0..u32::try_from(tables.places.len()).unwrap_or(u32::MAX) {
            let home = if crates.has_roots(folder) {
                Some(folder)
            } else {
                let above = tables.places.above(folder);
                above.and_then(|above| homes[above as usize])
            };
            homes.push(home);
        }
        Self {
            tables,
            crates,
            homes,
        }
    }

    /// Puts the files behind an import into `files`.
    pub(super) fn find(
        &self,
        record: &FileRecord,
        (row, import): (u32, &Import),
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let own = Use {
            record,
            row,
            scope: of_import(record, import),
            hops: HOPS,
        };
        if import.form == ImportForm::Module {
            return self.declared(own, import, files);
        }
        let names = import.names.of(&record.import_names);
        if names.is_empty() {
            return self.follow(own, import, (None, &[]), files);
        }
        let mut all: Option<Found> = None;
        for name in names {
            let found = self.follow(own, import, (Some(name.name), &[]), files)?;
            // One name in doubt makes the import a doubt, and the other names cannot hide it.
            if found == Found::Nothing || all.is_some_and(|all| all != found) {
                return Ok(Found::Nothing);
            }
            all = Some(found);
        }
        Ok(all.unwrap_or(Found::Nothing))
    }

    /// The file that a `mod x;` makes a module.
    fn declared(
        &self,
        own: Use<'_>,
        import: &Import,
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let project = self.tables.project;
        let around = self.start(own, 0);
        let module = around.and_then(|around| match import.file {
            Some(path) => around.at_path(self.tables, project.name(path)),
            None => around.in_its_file(self.tables, plain(project.name(import.path))),
        });
        self.end(module, &[], files)
    }

    /// Follows the path of `import` with `name` and then `rest` behind it.
    fn follow(
        &self,
        own: Use<'_>,
        import: &Import,
        (name, rest): (Option<NameId>, &[&str]),
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let project = self.tables.project;
        let text = project.name(import.path);
        let is_global = text.starts_with("::");
        let name = name.map(|name| project.name(name));
        let parts: Vec<&str> = text.split("::").chain(name).filter(is_name).collect();
        let parts: Vec<&str> = parts.iter().chain(rest).map(|part| plain(part)).collect();
        self.tables.work.draw(1 + parts.len() as u64)?;
        let outside = || match (text.is_empty(), import.names.of(&own.record.import_names)) {
            (true, [first, ..]) => Found::Outside(first.name),
            _ => Found::Outside(import.path),
        };
        let first_word = text.split("::").chain(name).find(|part| !part.is_empty());
        let is_own = import.level > 0 || matches!(first_word, Some("self" | "crate"));
        let Some(&first) = parts.first() else {
            // `extern crate self as x;` is the crate and not this module.
            let from = match import.form {
                ImportForm::Package => self.root(own.record.file),
                ImportForm::Path | ImportForm::Module => self.start(own, import.level),
            };
            return self.end(from, &[], files);
        };
        if is_own {
            let (from, parts) = if first == "crate" {
                (self.root(own.record.file), &parts[1..])
            } else {
                (self.start(own, import.level), &parts[..])
            };
            let path = UsePath {
                level: import.level,
                parts,
            };
            return self.inside(own, from, path, files);
        }
        let folder = self.tables.places.folder_of(own.record.file);
        let packages = &self.tables.packages;
        // "std" and "core" are always there, and so is each package of the manifest. A `use` that
        // could also mean a module of the same name does not compile (error E0659).
        if matches!(first, "std" | "core") {
            return Ok(outside());
        }
        let needed = packages.needs(&self.tables.places, Family::Rust, folder, first);
        let package = packages.named(Family::Rust, needed.unwrap_or(first), folder);
        if needed.is_some() {
            return match package {
                Named::No => Ok(outside()),
                Named::One(_) | Named::Several => self.library(package.only(), &parts[1..], files),
            };
        }
        if !is_global && import.form != ImportForm::Package {
            let path = UsePath {
                level: 0,
                parts: &parts,
            };
            let found = self.beside(own, path, files)?;
            if found != Found::Nothing {
                return Ok(found);
            }
        }
        match package {
            Named::One(_) | Named::Several => self.library(package.only(), &parts[1..], files),
            Named::No if matches!(first, "alloc" | "proc_macro" | "test") => Ok(outside()),
            Named::No if import.form == ImportForm::Package => Ok(Found::Nothing),
            Named::No => self.edition_2015(own, &parts, files),
        }
    }

    /// The module that a path with `level` times `super` starts from.
    fn start(&self, own: Use<'_>, level: u16) -> Option<Module<'_>> {
        let record = own.record;
        // The modules inside of the file, from the innermost outwards.
        let mut scopes = Vec::new();
        let mut scope = own.scope;
        while scope != TOP {
            scopes.push(scope);
            let owner = record.items.get(scope as usize)?.owner;
            scope = around(record, owner.map(RowId::row).filter(|&row| row < scope));
        }
        let level = usize::from(level);
        if let Some(above_file) = level.checked_sub(scopes.len() + 1) {
            return self.above_file(record.file, above_file + 1);
        }
        let mut module = Module::of_file(self.tables, &self.crates, record.file);
        for &inner in scopes[level.min(scopes.len())..].iter().rev() {
            let name = record.items.get(inner as usize)?.name;
            let name = plain(self.tables.project.name(name)).as_bytes();
            let folder = module.folder;
            module.scope = inner;
            module.folder = folder.and_then(|at| self.tables.places.below(at, name));
        }
        Some(module)
    }

    /// The names of the modules from the start of the crate to a file.
    fn path_of(&self, file: FileId) -> Option<(u32, Vec<&str>)> {
        let places = &self.tables.places;
        let mut folder = places.folder_of(file);
        let home = self.homes.get(folder as usize).copied().flatten()?;
        let mut parts = Vec::new();
        if !self.crates.is_root(file) {
            let stem = stem(self.tables, file);
            parts.extend((stem != "mod").then_some(stem));
            while folder != home {
                parts.push(std::str::from_utf8(places.name(folder)).ok()?);
                folder = places.above(folder)?;
            }
        }
        parts.reverse();
        Some((home, parts))
    }

    /// The start of the crate of a file.
    fn root(&self, file: FileId) -> Option<Module<'_>> {
        if self.crates.is_root(file) {
            return Some(Module::of_file(self.tables, &self.crates, file));
        }
        let (home, parts) = self.path_of(file)?;
        let first = parts.first().copied();
        Some(Module {
            holder: Holder::Roots(self.crates.with_module(home, first)),
            scope: TOP,
            folder: Some(home),
        })
    }

    /// The module `level` steps above that of a file.
    fn above_file(&self, file: FileId, level: usize) -> Option<Module<'_>> {
        let (_, parts) = self.path_of(file)?;
        let mut module = self.root(file)?;
        // More steps than modules: "there are too many leading `super` keywords" (E0433).
        for name in &parts[..parts.len().checked_sub(level)?] {
            module = module.child(self.tables, &self.crates, name)?;
        }
        Some(module)
    }

    /// Follows a path that starts at a module of this crate.
    fn inside(
        &self,
        own: Use<'_>,
        from: Option<Module<'_>>,
        path: UsePath<'_>,
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        // `self::x` can mean another import of this module, and `super::x` one in the same file.
        let start = self.start(own, 0);
        if from.is_some() && from == start && path.level == 0 && !path.parts.is_empty() {
            let found = self.beside(own, path, files)?;
            if found != Found::Nothing {
                return Ok(found);
            }
        }
        self.end(from, path.parts, files)
    }

    /// Follows a path from the module of the import itself: its modules and items, then its other
    /// imports, then what it imports with a star.
    fn beside(
        &self,
        own: Use<'_>,
        path: UsePath<'_>,
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let (Some(module), Some(&first)) = (self.start(own, 0), path.parts.first()) else {
            return Ok(Found::Nothing);
        };
        let tables = self.tables;
        let child = module.child(tables, &self.crates, first);
        if child.is_some_and(|child| child.holder != Holder::Unknown)
            || module.binds(tables, |bound| bound.is_item, first)
        {
            return self.end(Some(module), path.parts, files);
        }
        let get = |name: &str| {
            let bound = tables.names.get(own.record.file, module.scope, name);
            let row = bound.and_then(|bound| bound.import);
            row.filter(|&row| row != own.row)
        };
        if let Some(row) = get(first) {
            return self.through(own, row, path.parts, files);
        }
        // Only the first star is followed. With a second one the name could come from either.
        match get("*") {
            Some(row) => self.through_star(own, row, path.parts, files),
            None => Ok(Found::Nothing),
        }
    }

    /// Follows another import of this module that brings the first part.
    fn through(
        &self,
        own: Use<'_>,
        row: u32,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let (Some(import), Some(hops)) = (
            own.record.imports.get(row as usize),
            own.hops.checked_sub(1),
        ) else {
            return Ok(Found::Nothing);
        };
        let next = Use {
            row,
            scope: of_import(own.record, import),
            hops,
            ..own
        };
        let project = self.tables.project;
        let mut names = import.names.of(&own.record.import_names).iter();
        let name = names.find(|name| plain(project.name(name.here)) == parts[0]);
        let name = name.map(|name| name.name);
        self.follow(next, import, (name, &parts[1..]), files)
    }

    /// Follows `use a::*` to a module or an item with the name of the first part.
    fn through_star(
        &self,
        own: Use<'_>,
        row: u32,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let Some(import) = own.record.imports.get(row as usize) else {
            return Ok(Found::Nothing);
        };
        let text = self.tables.project.name(import.path);
        let mut path = text.split("::").filter(is_name).peekable();
        let from = if path.next_if_eq(&"crate").is_some() {
            self.root(own.record.file)
        } else if import.level > 0 || text == "self" || text.starts_with("self::") {
            self.start(own, import.level)
        } else {
            None
        };
        let module = path.try_fold(from, |at, name| {
            let next = at?.child(self.tables, &self.crates, plain(name))?;
            Some(Some(next))
        });
        let Some(Some(module)) = module else {
            return Ok(Found::Nothing);
        };
        let is_there = module.child(self.tables, &self.crates, parts[0]).is_some()
            || module.binds(self.tables, |_| true, parts[0]);
        if is_there {
            self.end(Some(module), parts, files)
        } else {
            Ok(Found::Nothing)
        }
    }

    /// Before the edition of 2018 a path without `self` starts at the crate. The manifest rows do
    /// not hold the edition. In a newer one such a path does not compile, so nothing gets wrong.
    fn edition_2015(
        &self,
        own: Use<'_>,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let root = self.root(own.record.file);
        let child = root.and_then(|root| root.child(self.tables, &self.crates, parts[0]));
        if child.is_some_and(|child| child.holder != Holder::Unknown) {
            return self.end(root, parts, files);
        }
        Ok(Found::Nothing)
    }

    /// Follows a path in the library of another package. `None` when it is not known which one.
    fn library(
        &self,
        package: Option<u32>,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let library = package.and_then(|package| self.crates.library(package));
        let library = library.filter(|spot| spot.is_sure);
        let root = library.map(|spot| Module::of_file(self.tables, &self.crates, spot.file));
        self.end(root, parts, files)
    }

    /// Goes down from `from` as long as there are modules, and takes the file of the last one.
    fn end(
        &self,
        from: Option<Module<'_>>,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let Some(mut module) = from else {
            return Ok(Found::Nothing);
        };
        let mut rest = parts;
        while let [first, after @ ..] = rest {
            let Some(next) = module.child(self.tables, &self.crates, first) else {
                break;
            };
            module = next;
            rest = after;
        }
        let has_rest = |first: &str| {
            module.scope == TOP
                || [first, "*"]
                    .iter()
                    .any(|name| module.binds(self.tables, |_| true, name))
        };
        let is_known = rest.first().is_none_or(|first| has_rest(first));
        let found = module.files();
        self.tables
            .work
            .draw(EDGE_STEPS.saturating_mul(found.len() as u64))?;
        if found.is_empty() || !is_known {
            return Ok(Found::Nothing);
        }
        files.extend(found);
        Ok(Found::Files)
    }
}
