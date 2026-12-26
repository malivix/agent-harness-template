//! The `RustCrates` type.

use std::collections::HashMap;
use std::path::Path;

use super::super::super::facts::{FileId, Import, ImportForm, Item, ItemKind, SourceLanguage};
use super::super::super::{BitSet, ProjectSettings};
use super::Tables;
use super::bound_names::plain;
use super::packages::Family;
use super::places::Spot;

/// Where the crates of the project start.
///
/// A manifest names some of these files, and Cargo finds the others by their place
/// (<https://doc.rust-lang.org/cargo/reference/cargo-targets.html#target-auto-discovery>).
pub(super) struct RustCrates<'a> {
    /// The files where a crate starts, by folder.
    roots: HashMap<u32, Vec<FileId>>,
    is_root: BitSet,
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
            declared: HashMap::new(),
            libraries: vec![None; settings.packages.len()],
        };
        let packages = &tables.packages;
        for (number, package) in packages.of(Family::Rust) {
            for entry in &package.entries {
                let Some(spot) = tables.places.file_at(entry) else {
                    continue;
                };
                own.add(tables, spot.file);
                let place = entry.strip_prefix(&package.folder).unwrap_or(entry);
                let library = &mut own.libraries[number as usize];
                if library.is_none() && !is_program(place) {
                    *library = Some(spot);
                }
            }
            if let Some(spot) = tables.places.file_at(&package.folder.join("src/lib.rs")) {
                own.libraries[number as usize] = Some(spot);
            }
        }
        for (file, source) in tables.project.sources().numbered() {
            if source.language != Some(SourceLanguage::Rust) {
                continue;
            }
            let folder = tables.places.folder_of(file);
            let around = packages.around(Family::Rust, folder);
            let Some(package) = around.and_then(|number| packages.get(number)) else {
                continue;
            };
            let place = source.path.strip_prefix(&package.folder);
            if place.is_ok_and(is_found_by_cargo) {
                own.add(tables, file);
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

/// True for the places where Cargo looks for crates. `place` is below the folder of the package.
fn is_found_by_cargo(place: &Path) -> bool {
    place == Path::new("src/lib.rs") || is_program(place)
}

/// The same without the library.
fn is_program(place: &Path) -> bool {
    if place == Path::new("src/main.rs") || place == Path::new("build.rs") {
        return true;
    }
    let folders = ["src/bin", "tests", "examples", "benches"];
    let Some(rest) = folders
        .iter()
        .find_map(|folder| place.strip_prefix(folder).ok())
    else {
        return false;
    };
    match rest.components().count() {
        1 => rest.extension().is_some_and(|ending| ending == "rs"),
        2 => rest.file_name().is_some_and(|name| name == "main.rs"),
        _ => false,
    }
}
