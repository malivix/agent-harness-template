//! A project written as short lines, one for each import or item.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engine::answer::{Gap, LineRange, Reason};
use crate::engine::facts::{
    ByteOrigin, Change, FactSet, FileId, FileLook, FileRecord, Import, ImportForm, ImportKind,
    ImportName, Item, ItemKind, NameId, PathClass, RowId, Rows, SideSet, SourceFile,
    SourceLanguage, SourceSet, Visibility,
};
use crate::engine::{
    Dependency, DependencyKind, EntryKind, ImportAlias, ImportGraph, NameTable, PackageEntry,
    Project, ProjectParts, ProjectSettings, SourcePackage, Work, imports,
};

/// The parts of a project that a test sets.
#[derive(Clone)]
pub(super) struct World {
    /// Path, lines, whether it was read, and its sides.
    pub(super) files: BTreeMap<String, (Vec<String>, bool, SideSet)>,
    pub(super) settings: ProjectSettings,
}

impl World {
    pub(super) fn new() -> Self {
        Self {
            files: BTreeMap::new(),
            settings: ProjectSettings {
                packages: Vec::new(),
                aliases: Vec::new(),
                source_folders: Vec::new(),
                gaps: Vec::new(),
            },
        }
    }

    pub(super) fn file(mut self, path: &str, lines: &[&str]) -> Self {
        let lines = lines.iter().map(|&line| line.to_owned()).collect();
        self.files
            .insert(path.to_owned(), (lines, true, SideSet::HEAD));
        self
    }

    pub(super) fn files(self, paths: &[&str]) -> Self {
        paths.iter().fold(self, |own, path| own.file(path, &[]))
    }

    /// A file that stands in the list and has no record.
    pub(super) fn unread(mut self, path: &str, side: SideSet) -> Self {
        self.files
            .insert(path.to_owned(), (Vec::new(), false, side));
        self
    }

    /// `needs` and `entries` are lists with spaces between. `a=b` needs `b` and calls it `a`, and
    /// `a=-` needs `a` from elsewhere. What
    /// starts with `build:` is for a build script, and a `.rs` that is no `lib.rs` is a program.
    pub(super) fn package(mut self, name: &str, folder: &str, entries: &str, needs: &str) -> Self {
        let names = |list: &str| {
            list.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let language = {
            let mut inside = self.files.keys().filter(|path| path.starts_with(folder));
            let found = inside.find_map(|path| SourceLanguage::of(Path::new(path)));
            found.unwrap_or(SourceLanguage::Go)
        };
        self.settings.packages.push(SourcePackage {
            language,
            name: name.to_owned(),
            folder: PathBuf::from(folder),
            entries: names(entries).iter().map(|entry| entry_of(entry)).collect(),
            dependencies: needs
                .split_whitespace()
                .map(|need| {
                    let (need, kind) = match need.strip_prefix("build:") {
                        Some(need) => (need, DependencyKind::Build),
                        None => (need, DependencyKind::Normal),
                    };
                    let (own, package) = need.split_once('=').unwrap_or((need, need));
                    Dependency {
                        name: own.to_owned(),
                        package: (package != "-").then(|| package.to_owned()),
                        kind,
                    }
                })
                .collect(),
        });
        self
    }

    pub(super) fn alias(mut self, folder: &str, pattern: &str, targets: &[&str]) -> Self {
        self.settings.aliases.push(ImportAlias {
            folder: PathBuf::from(folder),
            pattern: pattern.to_owned(),
            targets: targets.iter().map(|&target| target.to_owned()).collect(),
        });
        self
    }

    pub(super) fn gap(mut self) -> Self {
        self.settings.gaps.push(Gap::whole(Reason::Unreadable));
        self
    }

    /// A manifest that was not read.
    pub(super) fn gap_in(mut self, manifest: &str) -> Self {
        let path = Arc::from(Path::new(manifest));
        self.settings
            .gaps
            .push(Gap::file(&path, Reason::Unreadable));
        self
    }

    pub(super) fn project(&self) -> Project {
        let mut names = NameTable::default();
        let mut records = Vec::new();
        let mut files = Vec::new();
        for (number, (path, (lines, is_read, side))) in (0..).zip(&self.files) {
            let language = SourceLanguage::of(Path::new(path));
            if let (Some(language), true) = (language, is_read) {
                let mut record = FileRecord::empty(FileId(number), language);
                record.tokens = u32::try_from(lines.len()).unwrap() * 5;
                fill(&mut record, lines, &mut names);
                records.push(Arc::new(record));
            }
            files.push(SourceFile {
                path: Arc::from(Path::new(path)),
                language,
                class: PathClass::Product,
                new_class: None,
                hidden: false,
                side: *side,
                origin: ByteOrigin::Disk,
                size: 1,
                look: FileLook::Unknown,
            });
        }
        let sources = SourceSet {
            root: PathBuf::new(),
            files,
            gaps: Vec::new(),
            change: Change {
                head: None,
                bases: Err(Reason::NoMergeBase),
                files: Vec::new(),
                commits: Vec::new(),
            },
        };
        let parts = ProjectParts {
            sources: Arc::new(sources),
            records,
            names: Arc::new(names),
            kept: Vec::new(),
            pairs: Vec::new(),
            settings: self.settings.clone(),
        };
        Project::new(parts, 40)
    }

    pub(super) fn graph(&self) -> (Project, ImportGraph) {
        let project = self.project();
        let work = Work::new(u64::MAX, None, FactSet::default());
        let graph = imports(&project, &self.settings, &work).unwrap();
        (project, graph)
    }

    /// What each import of `path` leads to: files with `, ` between, `out: name` or `?`.
    pub(super) fn found(&self, path: &str) -> Vec<String> {
        let (project, graph) = self.graph();
        let file = project.sources().numbered();
        let (file, _) = file
            .into_iter()
            .find(|(_, own)| *own.path == *Path::new(path))
            .unwrap();
        let record = project.record(file).unwrap();
        (0..)
            .zip(&record.imports)
            .map(|(row, import)| {
                let to = |edge: &&crate::engine::ImportEdge| edge.import == row;
                let edges: Vec<String> = graph
                    .of(file)
                    .iter()
                    .filter(to)
                    .map(|edge| {
                        project
                            .sources()
                            .file(edge.to)
                            .unwrap()
                            .path
                            .display()
                            .to_string()
                    })
                    .collect();
                let mut outside = graph.outside.iter();
                let outside = outside.find(|own| own.from == file && own.import == row);
                let lines = Some(LineRange::one(import.line));
                let is_open = graph
                    .unresolved
                    .iter()
                    .any(|gap| *gap.path == *Path::new(path) && gap.lines == lines);
                match (edges.is_empty(), outside, is_open) {
                    (false, None, false) => edges.join(", "),
                    (true, Some(own), false) => format!("out: {}", project.name(own.path)),
                    (true, None, true) => "?".to_owned(),
                    other => panic!("{path} {import:?} is in several lists or none: {other:?}"),
                }
            })
            .collect()
    }
}

fn kind_of(text: &str) -> ItemKind {
    match text.split_once(' ') {
        Some(("mod", _)) => ItemKind::Module,
        Some(("struct", _)) => ItemKind::Type,
        _ => ItemKind::Function,
    }
}

fn entry_of(text: &str) -> PackageEntry {
    let (path, kind) = match text.strip_prefix("build:") {
        Some(path) => (path, EntryKind::Build),
        None if SourceLanguage::of(Path::new(text)) == Some(SourceLanguage::Rust)
            && !text.ends_with("lib.rs") =>
        {
            (text, EntryKind::Program)
        }
        None => (text, EntryKind::Library),
    };
    PackageEntry {
        path: PathBuf::from(path),
        kind,
    }
}

/// Reads the lines of a file into its record. A line is an import, or an item that starts with
/// `fn`, `struct`, `def` or `mod`. An import with `pub` before it hands on what it brings. `mod x {` lasts until its `}`. `mod x; y.rs` is a module in that file.
fn fill(record: &mut FileRecord, lines: &[String], names: &mut NameTable) {
    let mut items: Vec<Item> = Vec::new();
    let mut found: Vec<Import> = Vec::new();
    let mut brought: Vec<ImportName> = Vec::new();
    let mut open: Vec<u32> = Vec::new();
    for (line, text) in (1..).zip(lines) {
        if text == "}" {
            let row = open.pop().unwrap();
            items[row as usize].lines.last = line;
            continue;
        }
        let hands_on = text.starts_with("pub ");
        let text = text.trim_start_matches("pub ");
        let is_import = text.starts_with("mod ") && text.contains(';');
        let item = ["fn ", "struct ", "def ", "mod "]
            .iter()
            .find_map(|start| text.strip_prefix(start))
            .filter(|_| !is_import);
        if let Some(name) = item {
            let kind = kind_of(text);
            let owner = open.last().map(|&row| RowId::new(row));
            if name.ends_with('{') {
                open.push(u32::try_from(items.len()).unwrap());
            }
            let name = names.add(name.trim_end_matches([' ', '{'])).unwrap();
            items.push(Item {
                name,
                kind,
                visibility: Visibility::Public,
                signature: name,
                owner,
                is_local: false,
                lines: LineRange::one(line),
            });
            continue;
        }
        let (form, text) = match text.split_once(' ') {
            Some(("mod", rest)) => (ImportForm::Module, rest),
            Some(("extern", rest)) => (ImportForm::Package, rest),
            _ => (ImportForm::Path, text),
        };
        let (text, file) = text.split_once("; ").unwrap_or((text, ""));
        let (text, new_name) = match text.split_once(" as ") {
            Some((text, name)) if !text.contains([' ', '{']) => (text, name),
            _ => (text, ""),
        };
        // The reader notes the `::` and does not keep it in the path.
        let is_global = text.starts_with("::");
        let text = text.trim_start_matches("::");
        let (level, path, list) = split(record.language, text.trim_end_matches(';'));
        let start = u32::try_from(brought.len()).unwrap();
        for name in list {
            let (name, here) = name.split_once(" as ").unwrap_or((name, name));
            let mut add = |word: &str| -> NameId { names.add(word).unwrap() };
            brought.push(ImportName {
                name: add(name),
                here: add(here),
            });
        }
        found.push(Import {
            path: names.add(path).unwrap(),
            names: Rows {
                start,
                end: u32::try_from(brought.len()).unwrap(),
            },
            here: (!new_name.is_empty()).then(|| names.add(new_name).unwrap()),
            file: (!file.is_empty()).then(|| names.add(file).unwrap()),
            owner: open.last().map(|&row| RowId::new(row)),
            level,
            form,
            kind: ImportKind::Normal,
            hands_on,
            is_global,
            line,
        });
    }
    record.items = items.into();
    record.imports = found.into();
    record.import_names = brought.into();
}

/// The level, the path and the names of an import, as the readers write them.
fn split(language: SourceLanguage, text: &str) -> (u16, &str, Vec<&str>) {
    match language {
        SourceLanguage::Rust => {
            let (path, names) = text.split_once(" {").unwrap_or((text, ""));
            let mut path = path;
            let mut level = 0;
            while let Some(rest) = path.strip_prefix("super").filter(|_| is_super(path)) {
                path = rest.strip_prefix("::").unwrap_or(rest);
                level += 1;
            }
            (level, path, parts(names.trim_end_matches('}')))
        }
        SourceLanguage::Python => match text.strip_prefix("from ") {
            Some(rest) => {
                let (path, names) = rest.split_once(" import ").unwrap();
                let name = path.trim_start_matches('.');
                (
                    u16::try_from(path.len() - name.len()).unwrap(),
                    name,
                    parts(names),
                )
            }
            None => (0, text.strip_prefix("import ").unwrap(), Vec::new()),
        },
        SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript
        | SourceLanguage::Go => (0, text, Vec::new()),
    }
}

fn is_super(path: &str) -> bool {
    path == "super" || path.starts_with("super::")
}

fn parts(names: &str) -> Vec<&str> {
    names.split(", ").filter(|name| !name.is_empty()).collect()
}
