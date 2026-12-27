//! The `Meaning` type.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use super::View;
use crate::engine::answer::Gap;
use crate::engine::facts::{SideSet, SourceFile};
use crate::engine::{EntryKind, Project, ProjectSettings, SourcePackage};

/// Files that an import names by their folder.
pub(super) const ENTRIES: [&str; 5] = ["__init__", "index", "lib", "main", "mod"];

/// Whether the same words in an import can lead to something else since one merge base.
#[derive(Debug)]
pub(super) struct Meaning<'a> {
    head: &'a ProjectSettings,
    base: &'a ProjectSettings,
    /// A setting that nobody could read is another text now.
    has_new_gap: bool,
    /// The names of files and folders that are gone.
    gone: BTreeSet<&'a str>,
    /// Those that were not there.
    come: BTreeSet<&'a str>,
}

impl<'a> Meaning<'a> {
    /// Beside the merge base at the position `at`.
    pub(super) fn new(view: &View<'a>, base: &'a Project, at: usize) -> Self {
        let files = &view.sources().files;
        let (head, base) = (view.head().settings(), base.settings());
        let gaps = || head.gaps.iter().chain(&base.gaps);
        let open: HashSet<&Path> = gaps().map(|gap| &*gap.path).collect();
        // What such a file extends can be the reason, and it has a name of the same form.
        let is_config = |path: &Path| {
            let name = path.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| name.starts_with("tsconfig") || name.starts_with("jsconfig"))
        };
        let has_config = open.iter().any(|path| is_config(path));
        let mut changed = files.iter().filter(|file| !is_same_at(file, at));
        let has_new_gap =
            changed.any(|file| open.contains(&*file.path) || (has_config && is_config(&file.path)));
        let (now, before) = (
            Paths::new(files, SideSet::HEAD),
            Paths::new(files, SideSet::base(at)),
        );
        Self {
            head,
            base,
            has_new_gap,
            gone: before.without(&now),
            come: now.without(&before),
        }
    }

    /// True when each other name for a path that stood at the base still stands.
    pub(super) fn keeps_paths(&self) -> bool {
        let folders: HashSet<_> = self.head.source_folders.iter().collect();
        let aliases: HashSet<_> = self.head.aliases.iter().collect();
        !self.has_new_gap
            && self
                .base
                .source_folders
                .iter()
                .all(|own| folders.contains(own))
            && self.base.aliases.iter().all(|own| aliases.contains(own))
    }

    /// True when the settings of both sides say the same about each import that has no target.
    pub(super) fn is_kept(&self) -> bool {
        let names = |own: &'a ProjectSettings| own.packages.iter().map(starts);
        !self.has_new_gap
            && self.head.aliases == self.base.aliases
            && self.head.source_folders == self.base.source_folders
            && paths(&self.head.gaps).eq(paths(&self.base.gaps))
            && names(self.head).eq(names(self.base))
    }

    /// The names of what is gone.
    pub(super) fn gone(&self) -> &BTreeSet<&'a str> {
        &self.gone
    }

    /// True when a file or a folder with a name in `import` is gone.
    pub(super) fn has_lost(&self, import: &str) -> bool {
        names_in(import).any(|name| self.gone.contains(name))
    }

    /// True when a file or a folder with a name in `import` came or is gone.
    pub(super) fn has_moved(&self, import: &str) -> bool {
        self.has_lost(import) || names_in(import).any(|name| self.come.contains(name))
    }
}

/// True for a version that stands at the head and at this merge base.
pub(super) fn is_same_at(file: &SourceFile, at: usize) -> bool {
    file.side.has(SideSet::HEAD) && file.side.has(SideSet::base(at))
}

fn paths(gaps: &[Gap]) -> impl Iterator<Item = &Path> {
    gaps.iter().map(|gap| &*gap.path)
}

/// Where a package stands and how others name it.
fn starts(own: &SourcePackage) -> (&Path, &str, Vec<&Path>) {
    let library = own.entries.iter();
    let library = library.filter(|entry| entry.kind == EntryKind::Library);
    let library = library.map(|entry| &*entry.path);
    (&own.folder, &own.name, library.collect())
}

/// The names that a file or a folder can have to be the target of `import`.
fn names_in(import: &str) -> impl Iterator<Item = &str> {
    let file = import.rsplit('/').next().unwrap_or(import);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let parts = import.split(['/', '.', ':']);
    parts.chain([file, stem]).filter(|part| !part.is_empty())
}

/// The files and the folders of one side.
struct Paths<'a> {
    files: HashSet<&'a Path>,
    folders: HashSet<&'a Path>,
}

impl<'a> Paths<'a> {
    fn new(files: &'a [SourceFile], side: SideSet) -> Self {
        let mut paths = Self {
            files: HashSet::new(),
            folders: HashSet::new(),
        };
        for file in files.iter().filter(|file| file.side.has(side)) {
            paths.files.insert(&file.path);
            let mut above = file.path.ancestors().skip(1);
            // Those above a known one are known.
            while above
                .next()
                .is_some_and(|folder| paths.folders.insert(folder))
            {}
        }
        paths
    }

    /// The names of what the other side does not have. The first file of a folder counts for the
    /// folder.
    fn without(&self, other: &Self) -> BTreeSet<&'a str> {
        let mut names = BTreeSet::new();
        for path in self.files.difference(&other.files) {
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            names.extend(stem);
            let is_entry = stem.is_some_and(|stem| ENTRIES.contains(&stem));
            let mut above = path.ancestors().skip(1);
            let first = above.next().filter(|_| is_entry);
            let lost = path.ancestors().skip(1);
            let lost = lost.take_while(|folder| !other.folders.contains(folder));
            let folders = first.into_iter().chain(lost);
            names.extend(folders.filter_map(|folder| folder.file_name()?.to_str()));
        }
        names
    }
}
