//! The `RustCrates` type.

use std::collections::HashMap;

use super::super::super::facts::{FileId, Import, ImportForm, Item, ItemKind};
use super::super::super::{BitSet, EntryKind, ProjectSettings};
use super::Tables;
use super::bound_names::plain;
use super::packages::Family;
use super::places::Spot;

/// Where the crates of the project start, as the settings say. A search by place would be wrong
/// where a manifest turns it off, as with `autotests = false`.
pub(super) struct RustCrates<'a> {
    /// The files where a crate starts, by folder.
    roots: HashMap<u32, Vec<FileId>>,
    is_root: BitSet,
    /// The build scripts among them.
    is_build: BitSet,
    /// Which roots of a folder have the module `name`.
    declared: HashMap<(u32, &'a str), Vec<FileId>>,
    /// The library of each package.
    libraries: Vec<Option<Spot>>,
}

impl<'a> RustCrates<'a> {
    pub(super) fn new(tables: &Tables<'a>, settings: &ProjectSettings) -> Self {
        let mut own = Self {
            roots: HashMap::new(),
            is_root: BitSet::default(),
            is_build: BitSet::default(),
            declared: HashMap::new(),
            libraries: vec![None; settings.packages.len()],
        };
        let packages = &tables.packages;
        for (number, package) in packages.of(Family::Rust) {
            for entry in &package.entries {
                let Some(spot) = tables.places.file_at(&entry.path) else {
                    continue;
                };
                own.add(tables, spot.file);
                match entry.kind {
                    EntryKind::Library => own.libraries[number as usize] = Some(spot),
                    EntryKind::Program => {}
                    EntryKind::Build => {
                        own.is_build.insert(spot.file.0);
                    }
                }
            }
        }
        own
    }

    fn add(&mut self, tables: &Tables<'a>, file: FileId) {
        if !self.is_root.insert(file.0) {
            return;
        }
        let folder = tables.places.folder_of(file);
        self.roots.entry(folder).or_default().push(file);
        let Some(record) = tables.project.record(file) else {
            return;
        };
        let project = tables.project;
        let mut declare = |name: &'a str| {
            let name = plain(name);
            let files = self.declared.entry((folder, name)).or_default();
            if files.last() != Some(&file) {
                files.push(file);
            }
        };
        let is_module = |item: &&Item| item.owner.is_none() && item.kind == ItemKind::Module;
        for item in record.items.iter().filter(is_module) {
            declare(project.name(item.name));
        }
        let is_declared =
            |import: &&Import| import.owner.is_none() && import.form == ImportForm::Module;
        for import in record.imports.iter().filter(is_declared) {
            declare(project.name(import.path));
        }
    }

    /// True when a crate starts at `file`.
    pub(super) fn is_root(&self, file: FileId) -> bool {
        self.is_root.contains(file.0)
    }

    /// True when a build script starts at `file`.
    pub(super) fn is_build(&self, file: FileId) -> bool {
        self.is_build.contains(file.0)
    }

    /// True when a crate starts at a file in `folder`.
    pub(super) fn has_roots(&self, folder: u32) -> bool {
        self.roots.contains_key(&folder)
    }

    /// The crates of `folder` that the module `name` belongs to: those that declare it, or the only
    /// one there. Empty when that is not known. A file can belong to a library and to a program.
    pub(super) fn with_module<'s>(&'s self, folder: u32, name: Option<&'s str>) -> &'s [FileId] {
        let declared = name.and_then(|name| self.declared.get(&(folder, name)));
        if let Some(files) = declared {
            return files;
        }
        match self.roots.get(&folder) {
            Some(files) if files.len() == 1 => files,
            _ => &[],
        }
    }

    /// The library of a package.
    pub(super) fn library(&self, package: u32) -> Option<Spot> {
        self.libraries.get(package as usize).copied().flatten()
    }
}
