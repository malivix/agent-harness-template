//! The `Module` type.

use super::super::super::facts::FileId;
use super::Tables;
use super::bound_names::Kinds;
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

    /// The module `name` in this one, when it has one: that of a `mod name;`, or of a `mod name { }`.
    ///
    /// Where nothing here has the name, something unseen must bring it, most often a macro around
    /// `mod name;`. Then a file at its place is taken, but not when a star can bring the name too,
    /// and never one where a crate starts: `tests/serde.rs` is a test and not what `use serde::X` in
    /// `tests/all.rs` means.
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
        let get = |&file: &FileId| Some((file, tables.names.get(file, self.scope, name)?));
        let mut bounds = self.files().iter().filter_map(get).peekable();
        if bounds.peek().is_none() {
            if self.has_stars(tables) {
                return None;
            }
            let there = self.in_its_file(tables, name);
            let is_module = |found: &Self| !found.files().iter().any(|&file| crates.is_root(file));
            // A folder without the file: its module stands in one that was not found.
            return there.filter(is_module).or(below.map(|_| unknown));
        }
        let mut inside = None;
        for (file, bound) in bounds {
            if bound.kinds.has_any(Kinds::DECLARED) {
                let found = match bound.path {
                    Named::One(path) => self.at_path(tables, tables.project.name(path)),
                    Named::No => self.in_its_file(tables, name),
                    Named::Several => None,
                };
                // Its file was not found: a build makes it, or nobody read it.
                return found.or(Some(unknown));
            }
            inside = inside.or(bound.module.map(|scope| (file, scope)));
        }
        inside.map(|(file, scope)| Self {
            holder: Holder::File(file),
            scope,
            folder: below,
        })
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

    /// What has the name in it, and what of that code outside of it sees.
    pub(super) fn kinds(&self, tables: &Tables<'_>, name: &str) -> (Kinds, Kinds) {
        let get = |&file: &FileId| tables.names.get(file, self.scope, name);
        let bounds = self.files().iter().filter_map(get);
        bounds.fold(Default::default(), |(all, open), bound| {
            (all.or(bound.kinds), open.or(bound.handed_on))
        })
    }

    /// True when it has a `use a::*`, which can bring any name.
    pub(super) fn has_stars(&self, tables: &Tables<'_>) -> bool {
        let stars = |&file: &FileId| tables.names.stars(file, self.scope);
        self.files().iter().any(|file| !stars(file).is_empty())
    }

    /// True when both are the same place in one of the files.
    pub(super) fn meets(&self, other: &Self) -> bool {
        self.scope == other.scope && self.files().iter().any(|file| other.files().contains(file))
    }
}

/// The name of a file without `.rs`. Empty for a name that is no text, which no import can write.
pub(super) fn stem<'t>(tables: &Tables<'t>, file: FileId) -> &'t str {
    let source = tables.project.sources().file(file);
    let stem = source.and_then(|source| source.path.file_stem()?.to_str());
    stem.unwrap_or("")
}
