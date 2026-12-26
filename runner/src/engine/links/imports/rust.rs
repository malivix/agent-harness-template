//! Imports of Rust.

use super::super::super::answer::Reason;
use super::super::super::facts::{FileId, FileRecord, Import, ImportForm, NameId, RowId};
use super::super::super::{ProjectSettings, Work};
use super::bound_names::{Kinds, plain};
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
    work: &'r Work,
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
        work: &Work,
    ) -> Result<Found, Reason> {
        let own = Use {
            record,
            work,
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
        self.end(own, module, &[], files)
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
        let name = name.map(|name| project.name(name));
        let parts: Vec<&str> = text.split("::").chain(name).filter(is_name).collect();
        let parts: Vec<&str> = parts.iter().chain(rest).map(|part| plain(part)).collect();
        own.work.draw(1 + parts.len() as u64)?;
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
            return self.end(own, from, &[], files);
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
        let (places, packages) = (&self.tables.places, &self.tables.packages);
        let folder = places.folder_of(own.record.file);
        // "std" and "core" are always there, and so is each package of the manifest.
        let is_std = matches!(first, "std" | "core");
        let is_build = self.is_build(own.record.file);
        let needed = packages.needs(places, Family::Rust, (folder, is_build), first);
        let package = match needed {
            Some(need) => packages.meant(Family::Rust, need, folder),
            None => packages.named(Family::Rust, first, folder),
        };
        if is_std || needed.is_some() {
            // A `use` that can also mean a module here does not compile (error E0659), so
            // something about the module or about the package is not understood.
            let is_module = |here: Module<'_>| {
                let (kinds, _) = here.kinds(self.tables, first);
                kinds.has_any(Kinds::MODULE)
            };
            if import.form == ImportForm::Path
                && !import.is_global
                && self.start(own, 0).is_some_and(is_module)
            {
                return Ok(Found::Nothing);
            }
            return match package {
                Named::One(_) | Named::Several if !is_std => {
                    self.library(own, package.only(), &parts[1..], files)
                }
                Named::No | Named::One(_) | Named::Several => Ok(outside()),
            };
        }
        if !import.is_global && import.form != ImportForm::Package {
            let path = UsePath {
                level: 0,
                parts: &parts,
            };
            let found = self.beside(own, path, files)?;
            if found != Found::Nothing {
                return Ok(found);
            }
        }
        // Without a dependency only the library of the own package has a name here.
        let around = packages.around(Family::Rust, folder);
        let library = package.only().filter(|&library| around == Some(library));
        if library.is_some() {
            return self.library(own, library, &parts[1..], files);
        }
        if matches!(first, "alloc" | "proc_macro" | "test") {
            return Ok(outside());
        }
        if import.form == ImportForm::Package {
            return Ok(Found::Nothing);
        }
        self.edition_2015(own, &parts, files)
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
        self.end(own, from, path.parts, files)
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
        let (kinds, _) = module.kinds(tables, first);
        let wanted = if path.parts.len() == 1 {
            Kinds::ITEM
        } else {
            // The path goes on, and it does so behind no function.
            Kinds::TYPE
        };
        let child = module.child(tables, &self.crates, first);
        if child.is_some_and(|child| child.holder != Holder::Unknown) || kinds.has_any(wanted) {
            return self.end(own, Some(module), path.parts, files);
        }
        let bound = tables.names.get(own.record.file, module.scope, first);
        let row = bound.and_then(|bound| bound.import);
        if let Some(row) = row.filter(|&row| row != own.row) {
            return self.through(own, row, path.parts, files);
        }
        match self.through_stars(own, module, path.parts)? {
            Some(module) => self.end(own, Some(module), path.parts, files),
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

    /// The module whose `use a::*` in `here` brings the first part. `None` when that is not certain:
    /// then no star brings it, or another one could bring it too.
    fn through_stars<'s>(
        &'s self,
        own: Use<'_>,
        here: Module<'_>,
        parts: &[&str],
    ) -> Result<Option<Module<'s>>, Reason> {
        let mut found = None;
        for &row in self.tables.names.stars(own.record.file, here.scope) {
            if row == own.row {
                continue;
            }
            own.work.draw(1)?;
            let Some(module) = self.behind_star(own, row) else {
                return Ok(None);
            };
            if self.shows(own, module, parts) {
                if found.replace(module).is_some() {
                    return Ok(None);
                }
            } else if module.has_stars(self.tables) {
                return Ok(None);
            }
        }
        Ok(found)
    }

    /// The module `a` of a `use a::*`, when it is one of this crate that was read.
    fn behind_star(&self, own: Use<'_>, row: u32) -> Option<Module<'_>> {
        let import = own.record.imports.get(row as usize)?;
        let text = self.tables.project.name(import.path);
        let mut path = text.split("::").filter(is_name).peekable();
        let from = if path.next_if_eq(&"crate").is_some() {
            self.root(own.record.file)
        } else if import.level > 0 || text == "self" || text.starts_with("self::") {
            self.start(own, import.level)
        } else {
            None
        };
        let module = path.try_fold(from?, |at, name| {
            at.child(self.tables, &self.crates, plain(name))
        })?;
        (!module.files().is_empty()).then_some(module)
    }

    /// True when `module` has the first part and code at `own` sees it.
    fn shows(&self, own: Use<'_>, module: Module<'_>, parts: &[&str]) -> bool {
        let (kinds, open) = module.kinds(self.tables, parts[0]);
        let wanted = if parts.len() == 1 {
            Kinds::MODULE.or(Kinds::NO_MODULE)
        } else {
            Kinds::MODULE.or(Kinds::WAY)
        };
        open.has_any(wanted) || kinds.has_any(wanted) && self.is_within(own, module)
    }

    /// True when `own` stands in `module` or in a module below it. Such code sees all in it.
    fn is_within(&self, own: Use<'_>, module: Module<'_>) -> bool {
        let mut around = (0..=u16::MAX).map_while(|level| self.start(own, level));
        around.any(|around| around.meets(&module))
    }

    /// True when a build script holds `file`, and nothing else does.
    fn is_build(&self, file: FileId) -> bool {
        let root = self.root(file);
        let files = root.as_ref().map_or(&[][..], Module::files);
        !files.is_empty() && files.iter().all(|&start| self.crates.is_build(start))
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
            return self.end(own, root, parts, files);
        }
        Ok(Found::Nothing)
    }

    /// Follows a path in the library of another package. `None` when it is not known which one.
    fn library(
        &self,
        own: Use<'_>,
        package: Option<u32>,
        parts: &[&str],
        files: &mut Vec<FileId>,
    ) -> Result<Found, Reason> {
        let library = package.and_then(|package| self.crates.library(package));
        let library = library.filter(|spot| spot.is_sure);
        let root = library.map(|spot| Module::of_file(self.tables, &self.crates, spot.file));
        self.end(own, root, parts, files)
    }

    /// Goes down from `from` as long as there are modules, and takes the file of the last one.
    fn end(
        &self,
        own: Use<'_>,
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
            let (_, open) = module.kinds(self.tables, first);
            let other = if after.is_empty() {
                Kinds::NO_MODULE
            } else {
                Kinds::WAY
            };
            // `mod run; pub use run::run;`: from outside the name is the function.
            if open.has_any(other) && !open.has_any(Kinds::MODULE) && !self.is_within(own, module) {
                break;
            }
            module = next;
            rest = after;
        }
        let is_known = match rest {
            [] => true,
            [last] => {
                // A macro can make an item that nobody sees here, but not in a module in a file.
                let (kinds, _) = module.kinds(self.tables, last);
                module.scope == TOP
                    || kinds.has_any(Kinds::NO_MODULE)
                    || module.has_stars(self.tables)
            }
            [first, ..] => {
                let (kinds, _) = module.kinds(self.tables, first);
                kinds.has_any(Kinds::WAY) || module.has_stars(self.tables)
            }
        };
        let found = module.files();
        own.work
            .draw(EDGE_STEPS.saturating_mul(found.len() as u64))?;
        if found.is_empty() || !is_known {
            return Ok(Found::Nothing);
        }
        files.extend(found);
        Ok(Found::Files)
    }
}
