//! A project from the text of its files, read by the real readers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::engine::answer::Reason;
use crate::engine::facts::{
    ByteOrigin, Change, FactSet, FileId, FileLook, FileText, Link, PathClass, RowRef, SideSet,
    SourceFile, SourceLanguage, SourceSet, Tokens, Tree, TypeForm,
};
use crate::engine::links::{ImportGraph, call_links, imports, name_uses};
use crate::engine::{
    EntryKind, Fuel, NameTable, PackageEntry, Project, ProjectParts, ProjectSettings,
    SourcePackage, Work, record, tokens, tree,
};

/// Paths and texts, and what the manifests say.
pub(in crate::engine::links) struct Code {
    files: BTreeMap<String, String>,
    settings: ProjectSettings,
}

impl Code {
    pub(in crate::engine::links) fn new() -> Self {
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

    pub(in crate::engine::links) fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.to_owned(), text.to_owned());
        self
    }

    pub(in crate::engine::links) fn package(mut self, package: SourcePackage) -> Self {
        self.settings.packages.push(package);
        self
    }

    /// One crate at the root of the project.
    pub(super) fn crate_at(self, path: &str) -> Self {
        self.package(SourcePackage {
            language: SourceLanguage::Rust,
            name: "own".to_owned(),
            folder: PathBuf::new(),
            entries: vec![PackageEntry {
                path: PathBuf::from(path),
                kind: EntryKind::Library,
            }],
            dependencies: Vec::new(),
        })
    }

    /// The type that each block of methods in a file is for, and `?` when that is not certain.
    pub(super) fn types_of_blocks(&self, path: &str) -> Vec<String> {
        let (project, graph) = self.joined();
        let uses = name_uses(&project, &graph, &Self::work()).unwrap();
        let mut records = project.records().iter();
        let record = records.find(|record| place_of(&project, record.file) == path);
        let types = record.unwrap().types.iter();
        let blocks = types.filter(|own| own.form == TypeForm::Extension);
        let named = blocks.map(|own| {
            let file = record_file(&project, path);
            match uses.extended(RowRef {
                file,
                row: own.item,
            }) {
                Link::Certain(item) => project.name(project.item(item).unwrap().name).to_owned(),
                Link::Doubtful { .. } | Link::Missing | Link::Local | Link::Outside(_) => {
                    "?".to_owned()
                }
            }
        });
        named.collect()
    }

    pub(in crate::engine::links) fn work() -> Work {
        Work::new(u64::MAX, None, FactSet::default())
    }

    pub(in crate::engine::links) fn joined(&self) -> (Project, ImportGraph) {
        let mut names = NameTable::default();
        let mut files = Vec::new();
        let mut records = Vec::new();
        for (number, (path, text)) in (0..).zip(&self.files) {
            let language = SourceLanguage::of(Path::new(path)).unwrap();
            files.push(SourceFile {
                path: Arc::from(Path::new(path)),
                language: Some(language),
                class: if path.starts_with("tests/") {
                    PathClass::Test
                } else {
                    PathClass::Product
                },
                new_class: None,
                hidden: false,
                side: SideSet::HEAD,
                origin: ByteOrigin::Disk,
                size: 1,
                look: FileLook::Unknown,
            });
            let (mut read, mut found) = (Tokens::default(), Tree::default());
            let bytes = text.as_bytes();
            let mut fuel = Fuel::for_text(bytes.len());
            tokens(language, bytes, &mut fuel, &mut read).unwrap();
            fuel = Fuel::for_tree(read.len());
            tree(language, bytes, &read, &mut fuel, &mut found).unwrap();
            assert_eq!(found.gaps, [], "{text}");
            let file = FileText {
                id: FileId(number),
                file: &files[number as usize],
                language,
                text: bytes,
                tokens: &read,
                tree: &found,
            };
            records.push(Arc::new(record(&file, &mut names, &[]).unwrap()));
        }
        let sources = SourceSet {
            root: PathBuf::new(),
            files,
            gaps: Vec::new(),
            modules: Vec::new(),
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
        let project = Project::new(parts, 40);
        let graph = imports(&project, &self.settings, &Self::work()).unwrap();
        (project, graph)
    }

    /// The certain and the doubtful users of the item `name` in the file `path`.
    pub(super) fn users(&self, path: &str, name: &str) -> (Vec<String>, Vec<String>) {
        let all = self.users_of_each(path, name);
        assert_eq!(all.len(), 1, "one item {name} in {path}");
        all.into_iter().next().unwrap()
    }

    /// The certain users of each item `name` in the file `path`, and `?` for doubtful ones.
    pub(super) fn all_users(&self, path: &str, name: &str) -> Vec<String> {
        let all = self.users_of_each(path, name).into_iter();
        let said = all.map(|(certain, doubtful)| {
            let doubt = if doubtful.is_empty() { "" } else { ", ?" };
            certain.join(", ") + doubt
        });
        said.collect()
    }

    fn users_of_each(&self, path: &str, name: &str) -> Vec<(Vec<String>, Vec<String>)> {
        let (project, graph) = self.joined();
        let uses = name_uses(&project, &graph, &Self::work()).unwrap();
        let rows = uses.declarations(project.find(name).unwrap()).iter();
        let rows = rows.filter(|row| place_of(&project, row.file) == path);
        let all = rows.map(|&row| {
            let (users, count) = uses.users(row).unwrap();
            let mut certain: Vec<String> = users.map(|user| said(&project, user)).collect();
            let doubtful = certain.split_off(usize::try_from(count.certain).unwrap());
            assert_eq!(doubtful.len() as u64, count.doubtful);
            (certain, doubtful)
        });
        all.collect()
    }

    /// Where each call of the file `path` leads: `= file:line` for a certain target, `~ file:line
    /// count` for a doubtful one, `out name`, `local` or `none`.
    pub(in crate::engine::links) fn calls(&self, path: &str) -> Vec<String> {
        let (project, graph) = self.joined();
        let uses = name_uses(&project, &graph, &Self::work()).unwrap();
        let links = call_links(&project, &graph, &uses, &Self::work()).unwrap();
        let mut files = project.records().iter().map(|record| record.file);
        let file = files.find(|&file| place_of(&project, file) == path);
        let file = file.unwrap();
        let line = |row: RowRef| {
            let line = project.item(row).unwrap().lines.first;
            format!("{}:{line}", place_of(&project, row.file))
        };
        let calls = u32::try_from(project.record(file).unwrap().calls.len()).unwrap();
        let said = (0..calls).map(|row| match links.target(RowRef { file, row }) {
            Link::Certain(item) => {
                let call = project.record(file).unwrap().calls[row as usize];
                let caller = call.function.map_or(RowRef::top(file), |function| RowRef {
                    file,
                    row: function.row(),
                });
                assert!(links.callers(item).contains(&caller));
                assert!(caller.is_top() || links.calls_of(caller).contains(&row));
                format!("= {}", line(item))
            }
            Link::Doubtful { first, count } => format!("~ {} {count}", line(first)),
            Link::Missing => "none".to_owned(),
            Link::Local => "local".to_owned(),
            Link::Outside(name) => format!("out {}", project.name(name)),
        });
        said.collect()
    }
}

fn record_file(project: &Project, path: &str) -> FileId {
    let mut files = project.sources().numbered();
    files
        .find(|(_, file)| &*file.path == Path::new(path))
        .unwrap()
        .0
}

fn place_of(project: &Project, file: FileId) -> &str {
    let source = project.sources().file(file).unwrap();
    source.path.to_str().unwrap()
}

/// `a:f` for the function `f` in `a.rs`, and `a` for the top of the file.
fn said(project: &Project, user: RowRef) -> String {
    let stem = Path::new(place_of(project, user.file)).file_stem().unwrap();
    let stem = stem.to_str().unwrap();
    match project.function(user) {
        Some(function) => format!("{stem}:{}", project.name(function.name)),
        None => stem.to_owned(),
    }
}
