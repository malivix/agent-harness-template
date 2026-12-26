//! The `Module` type.

use super::super::super::facts::FileId;
use super::Tables;
use super::packages::Named;
use super::places::Spot;
use super::rust_crates::RustCrates;
use super::rust_scopes::TOP;

/// Which file holds a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Holder<'a> {
    /// This one.
    File(FileId),
    /// The start of each of these crates. None: it is not known which one.
    Roots(&'a [FileId]),
    /// A folder without a file for it, so the module stands in a file that was not found.
    Unknown,
}

/// A module of Rust while a path is followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Module<'a> {
    pub(super) holder: Holder<'a>,
    /// The module inside of the file, or [`TOP`].
    pub(super) scope: u32,
    /// Where the files of its own modules stand. `None` when there is no such folder.
    pub(super) folder: Option<u32>,
}

impl Module<'_> {
    /// The module of a file: `a.rs` has its modules in `a/`, and `mod.rs` and the start of a crate
    /// have them beside it
    /// (<https://doc.rust-lang.org/reference/items/modules.html#module-source-filenames>).
    pub(super) fn of_file(tables: &Tables<'_>, crates: &RustCrates<'_>, file: FileId) -> Self {
        let folder = tables.places.folder_of(file);
        let stem = stem(tables, file);
        let is_beside = crates.is_root(file) || stem == "mod";
        Self {
            holder: Holder::File(file),
            scope: TOP,
            folder: if is_beside {
                Some(folder)
            } else {
                tables.places.below(folder, stem.as_bytes())
            },
        }
    }

    /// The module `name` in this one.
    ///
    /// A file comes first, because an item can be `mod name;` as well as `mod name { }`. A file
    /// where a crate starts is a module only when it is declared: `tests/serde.rs` is a test and
    /// not what `use serde::X` in `tests/all.rs` means.
    pub(super) fn child(
        self,
        tables: &Tables<'_>,
        crates: &RustCrates<'_>,
        name: &str,
    ) -> Option<Self> {
        let below = self.below(tables, name);
        let unknown = Self {
            holder: Holder::Unknown,
            scope: TOP,
            folder: below,
        };
        let declared = self.files().iter().find_map(|&file| {
            let bound = tables.names.get(file, self.scope, name)?;
            bound.is_declared.then_some(bound.path)
        });
        match declared {
            Some(Named::One(path)) => {
                let moved = self.at_path(tables, tables.project.name(path));
                return moved.or(Some(unknown));
            }
            Some(Named::Several) => return Some(unknown),
            Some(Named::No) | None => {}
        }
        let is_module = |file| declared.is_some() || !crates.is_root(file);
        let found = self.in_its_file(tables, name);
        let found = found.filter(|found| found.files().iter().all(|&file| is_module(file)));
        if found.is_some() {
            return found;
        }
        let inside = self.files().iter().find_map(|&file| {
            let bound = tables.names.get(file, self.scope, name)?;
            Some((file, bound.module?))
        });
        if let Some((file, scope)) = inside {
            return Some(Self {
                holder: Holder::File(file),
                scope,
                folder: below,
            });
        }
        // Its file was not found: a build makes it, or nobody read it.
        if declared.is_some() {
            return Some(unknown);
        }
        // A folder can also hold no code at all and only share the name of an item.
        let below = below.filter(|_| !self.binds(tables, |_| true, name));
        below.map(|_| unknown)
    }

    /// The module of `mod name;` in this one: `name.rs` or `name/mod.rs`.
    pub(super) fn in_its_file(&self, tables: &Tables<'_>, name: &str) -> Option<Self> {
        let below = self.below(tables, name);
        let beside = tables.places.file(self.folder?, &format!("{name}.rs"));
        let spot = beside.or_else(|| tables.places.file(below?, "mod.rs"))?;
        Some(Self::of_spot(spot, below))
    }

    /// The module of `#[path = "x/y.rs"] mod name;` in this one. The path starts at the folder of
    /// the file, or in a module inside of the file at the folder of that module. Its own modules
    /// stand beside it
    /// (<https://doc.rust-lang.org/reference/items/modules.html#the-path-attribute>).
    pub(super) fn at_path(&self, tables: &Tables<'_>, path: &str) -> Option<Self> {
        let places = &tables.places;
        let from = if self.scope == TOP {
            places.folder_of(*self.files().first()?)
        } else {
            self.folder?
        };
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = places.walk(from, folder)?;
        Some(Self::of_spot(places.file(folder, name)?, Some(folder)))
    }

    fn of_spot(spot: Spot, folder: Option<u32>) -> Self {
        Self {
            holder: if spot.is_sure {
                Holder::File(spot.file)
            } else {
                Holder::Unknown
            },
            scope: TOP,
            folder,
        }
    }

    fn below(&self, tables: &Tables<'_>, name: &str) -> Option<u32> {
        tables.places.below(self.folder?, name.as_bytes())
    }

    /// The files that hold it.
    pub(super) fn files(&self) -> &[FileId] {
        match &self.holder {
            Holder::File(file) => std::slice::from_ref(file),
            Holder::Roots(files) => files,
            Holder::Unknown => &[],
        }
    }

    /// True when one of its files binds `name` in a way that `is_wanted` accepts.
    pub(super) fn binds(
        &self,
        tables: &Tables<'_>,
        is_wanted: impl Fn(super::bound_names::Bound) -> bool,
        name: &str,
    ) -> bool {
        let bound = |&file: &FileId| tables.names.get(file, self.scope, name);
        self.files().iter().filter_map(bound).any(is_wanted)
    }
}

/// The name of a file without `.rs`. Empty for a name that is no text, which no import can write.
pub(super) fn stem<'t>(tables: &Tables<'t>, file: FileId) -> &'t str {
    let source = tables.project.sources().file(file);
    let stem = source.and_then(|source| source.path.file_stem()?.to_str());
    stem.unwrap_or("")
}
