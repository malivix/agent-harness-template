//! The `Places` type.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Component, Path};

use super::super::super::facts::{FileId, SideSet, SourceLanguage};
use super::super::super::{Grouped, Project};

/// The root of the project.
pub(super) const ROOT: u32 = 0;

/// A file at a place where an import can lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    pub(super) file: FileId,
    /// It stands on this side for certain. A file without a record may belong to another side
    /// only, and then an import of it is a doubt.
    pub(super) is_sure: bool,
}

struct Folder<'a> {
    above: u32,
    name: &'a [u8],
}

/// All files of one side as a tree of folders with small numbers. A step down is one lookup, so
/// no path is ever put together.
///
/// Files of any kind are in it, because TypeScript imports JSON and styles too, and an unread
/// file still is the one that an import means.
pub(super) struct Places<'a> {
    folders: Vec<Folder<'a>>,
    below: HashMap<(u32, &'a [u8]), u32>,
    files: HashMap<(u32, &'a [u8]), Spot>,
    /// The folder of each file, by `FileId`. [`ROOT`] for one of another side.
    of_file: Vec<u32>,
    /// The Go files of each folder that a package is made of.
    go_files: Grouped<Spot>,
}

impl<'a> Places<'a> {
    pub(super) fn new(project: &'a Project) -> Self {
        let sources = project.sources();
        let sides = sides(project);
        let mut own = Self {
            folders: vec![Folder {
                above: ROOT,
                name: b"",
            }],
            below: HashMap::new(),
            files: HashMap::new(),
            of_file: vec![ROOT; sources.files.len()],
            go_files: Grouped::new(0, &[]),
        };
        let mut go_files = Vec::new();
        let mut records = project.records().iter().peekable();
        // Files are sorted by path, so most stand in the folder of the one before.
        let mut last = (Path::new(""), ROOT);
        for (file, source) in sources.numbered() {
            while records.next_if(|record| record.file < file).is_some() {}
            let has_record = records.peek().is_some_and(|record| record.file == file);
            let on_sides = sides.iter().filter(|&&side| source.side.has(side)).count();
            if !has_record && on_sides == 0 {
                continue;
            }
            let (Some(name), Some(parent)) = (source.path.file_name(), source.path.parent()) else {
                continue;
            };
            if parent != last.0 {
                last = (parent, own.add_folder(parent));
            }
            let folder = last.1;
            own.of_file[file.index()] = folder;
            let name = name.as_encoded_bytes();
            let spot = Spot {
                file,
                is_sure: has_record || on_sides == sides.len(),
            };
            let kept = own.files.entry((folder, name)).or_insert(spot);
            if spot.is_sure {
                *kept = spot;
            }
            if source.language == Some(SourceLanguage::Go) && is_package_file(name) {
                go_files.push((folder, spot));
            }
        }
        let count = u32::try_from(own.folders.len()).unwrap_or(u32::MAX);
        own.go_files = Grouped::new(count, &go_files);
        own
    }

    fn add_folder(&mut self, path: &'a Path) -> u32 {
        let mut folder = ROOT;
        for name in names(path) {
            let next = u32::try_from(self.folders.len()).unwrap_or(u32::MAX);
            let place = self.below.entry((folder, name)).or_insert(next);
            if *place == next {
                self.folders.push(Folder {
                    above: folder,
                    name,
                });
            }
            folder = *place;
        }
        folder
    }

    /// The number of folders. A folder has a larger number than the one above it.
    pub(super) fn len(&self) -> usize {
        self.folders.len()
    }

    /// The folder of a file.
    pub(super) fn folder_of(&self, file: FileId) -> u32 {
        self.of_file.get(file.index()).copied().unwrap_or(ROOT)
    }

    /// The folder above, or `None` at the root.
    pub(super) fn above(&self, folder: u32) -> Option<u32> {
        let own = self.folders.get(folder as usize)?;
        (folder != ROOT).then_some(own.above)
    }

    /// The name of a folder.
    pub(super) fn name(&self, folder: u32) -> &'a [u8] {
        self.folders
            .get(folder as usize)
            .map_or(b"", |own| own.name)
    }

    /// The folder `name` in `folder`.
    pub(super) fn below(&self, folder: u32, name: &[u8]) -> Option<u32> {
        self.below.get(&(folder, name)).copied()
    }

    /// The file `name` in `folder`.
    pub(super) fn file(&self, folder: u32, name: &str) -> Option<Spot> {
        self.files.get(&(folder, name.as_bytes())).copied()
    }

    /// The folder that a path with `/`, `.` and `..` leads to from `folder`. `None` when it is not
    /// there or lies above the root.
    pub(super) fn walk(&self, folder: u32, path: &str) -> Option<u32> {
        path.split('/').try_fold(folder, |at, part| match part {
            "" | "." => Some(at),
            ".." => self.above(at),
            name => self.below(at, name.as_bytes()),
        })
    }

    /// The folder at a path below the root.
    pub(super) fn folder_at(&self, path: &Path) -> Option<u32> {
        names(path).try_fold(ROOT, |at, name| self.below(at, name))
    }

    /// The file at a path below the root.
    pub(super) fn file_at(&self, path: &Path) -> Option<Spot> {
        let folder = self.folder_at(path.parent()?)?;
        let name = path.file_name()?.as_encoded_bytes();
        self.files.get(&(folder, name)).copied()
    }

    /// The Go files that make the package of a folder.
    pub(super) fn go_files(&self, folder: u32) -> &[Spot] {
        self.go_files.of(folder)
    }
}

/// The parts of a path below the root.
fn names(path: &Path) -> impl Iterator<Item = &[u8]> {
    path.components().filter_map(|part| match part {
        Component::Normal(name) => Some(OsStr::as_encoded_bytes(name)),
        Component::Prefix(_) | Component::RootDir | Component::CurDir | Component::ParentDir => {
            None
        }
    })
}

/// "Directory and file names that begin with `.` or `_` are ignored by the go tool", and an
/// importer never gets the files of the tests (`go help packages`, `go help test`).
fn is_package_file(name: &[u8]) -> bool {
    !name.ends_with(b"_test.go") && !name.starts_with(b"_") && !name.starts_with(b".")
}

/// The sides that this project can be: those on which all of its records stand. A project does
/// not say which one it is. Without a change there are several, and then they hold equal files.
fn sides(project: &Project) -> Vec<SideSet> {
    let mut sides: Vec<SideSet> = std::iter::once(SideSet::HEAD)
        .chain((0..4).map(SideSet::base))
        .collect();
    for record in project.records() {
        if let Some(source) = project.sources().file(record.file) {
            sides.retain(|&side| source.side.has(side));
        }
    }
    sides
}
