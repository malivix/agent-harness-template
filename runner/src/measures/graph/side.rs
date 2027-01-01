//! One side of the change as a graph of modules.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::engine::answer::{LineRange, Place, Reason};
use crate::engine::facts::{
    FileId, FileRecord, Import, ImportForm, ImportKind, ItemKind, NameId, PathClass, SourceFile,
    SourceLanguage, TypeForm,
};
use crate::engine::{Graph, ImportEdge, Project, Work};

/// An import from one module to another one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub(super) from: u32,
    pub(super) to: u32,
    /// The file with the import, and where it stands there.
    file: FileId,
    at: At,
}

/// Where an import stands in its file.
#[derive(Clone, Copy, Debug)]
enum At {
    /// Its row in the record.
    Row(u32),
    /// The line of a call that loads a module.
    Line(u32),
}

/// The modules of one side and the imports between them.
///
/// A module is a file, and in Go a folder: there all files of a folder are one package. Its number
/// is that of the file, or of the first file in the folder.
pub(super) struct Side<'a> {
    project: &'a Project,
    module_of: Vec<Option<u32>>,
    types: Types<'a>,
    pub(super) edges: Vec<Edge>,
}

/// Which imports count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Counted {
    /// Those that run when the file is loaded. A circle of them can fail or see half a module.
    AtLoad,
    /// Each one that makes the file need the other: those for types and those in functions too.
    Every,
    /// As `Every`, without those that only hand names on: the index of a folder needs nothing.
    Needed,
}

impl<'a> Side<'a> {
    /// Project-wide estimates need a target for every static import.
    pub(super) fn resolved(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let side = Self::new(project, Counted::Every, work)?;
        let open = &project.imports(work)?.unresolved;
        work.draw(1 + open.len() as u64)?;
        if open.iter().any(|link| side.module(link.from).is_some()) {
            return Err(Reason::UnclearLink);
        }
        Ok(side)
    }

    pub(super) fn new(project: &'a Project, counted: Counted, work: &Work) -> Result<Self, Reason> {
        let graph = project.imports(work)?;
        work.draw(1 + graph.edges.len() as u64 + project.records().len() as u64)?;
        let mut side = Self {
            project,
            module_of: modules(project),
            types: Types::new(project, work)?,
            edges: Vec::new(),
        };
        for edge in &graph.edges {
            side.edges.extend(side.counted(edge, counted));
        }
        if counted == Counted::AtLoad {
            work.draw(graph.loaded.len() as u64)?;
            for load in &graph.loaded {
                let ends = side
                    .module(load.from)
                    .zip(load.to.and_then(|to| side.module(to)));
                side.edges
                    .extend(ends.filter(|(from, to)| from != to).map(|(from, to)| Edge {
                        from,
                        to,
                        file: load.from,
                        at: At::Line(load.line),
                    }));
            }
        }
        Ok(side)
    }

    fn counted(&self, edge: &ImportEdge, counted: Counted) -> Option<Edge> {
        let (from, to) = (self.module(edge.from)?, self.module(edge.to)?);
        let record = self.project.record(edge.from)?;
        let import = record.imports.get(edge.import as usize)?;
        let is_counted =
            Self::may_count(record.language, import, (edge.kind, edge.hands_on), counted);
        let is_link = match record.language {
            SourceLanguage::Rust => {
                counted != Counted::AtLoad || !self.is_above(edge.to, edge.from)
            }
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                let is_gone =
                    counted == Counted::AtLoad && self.is_of_types(record, import, edge.to);
                !is_gone && !self.is_declared(import, edge.to)
            }
            // Each import of Python hands its names on, so that says nothing there.
            SourceLanguage::Python | SourceLanguage::Go => true,
        };
        (from != to && is_counted && is_link).then_some(Edge {
            from,
            to,
            file: edge.from,
            at: At::Row(edge.import),
        })
    }

    /// False for an import that is no link, wherever it leads.
    pub(super) fn may_count(
        language: SourceLanguage,
        import: &Import,
        (kind, hands_on): (ImportKind, bool),
        counted: Counted,
    ) -> bool {
        let is_counted = match counted {
            Counted::AtLoad => kind == ImportKind::Normal,
            Counted::Every | Counted::Needed => kind != ImportKind::TestOnly,
        };
        is_counted
            && match language {
                // `mod x;` says where the text of a part stands and needs nothing from it, and
                // `pub use` shows a name at another place. Rust loads no modules, so neither can
                // fail.
                SourceLanguage::Rust => import.form != ImportForm::Module && !hands_on,
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => counted != Counted::Needed || !hands_on,
                SourceLanguage::Python | SourceLanguage::Go => true,
            }
    }

    /// The text of a name.
    pub(super) fn name(&self, name: NameId) -> &'a str {
        self.project.name(name)
    }

    /// True when `above` is a module of Rust around `file`. A part that uses names of the whole is how
    /// the language is meant, and it is no circle that anybody would cut.
    fn is_above(&self, above: FileId, file: FileId) -> bool {
        let path = |id| self.project.sources().file(id).map(|own| &*own.path);
        let Some((above, file)) = path(above).zip(path(file)) else {
            return false;
        };
        let stem = above.file_stem().and_then(|stem| stem.to_str());
        let folder = match stem {
            Some("lib" | "main" | "mod") => above.parent().map(Path::to_path_buf),
            _ => Some(above.with_extension("")),
        };
        folder.is_some_and(|folder| file.starts_with(folder))
    }

    /// True when `to` only says which types a name has: a `.d.ts` file, or a `declare module` for the
    /// path. Every file with such a block for one name gets an edge, and none of them is loaded.
    fn is_declared(&self, import: &Import, to: FileId) -> bool {
        let path = self.project.name(import.path);
        let file = self.project.sources().file(to);
        let is_types = file.is_some_and(|file| {
            let own = file.path.as_os_str().as_encoded_bytes();
            [".d.ts", ".d.mts", ".d.cts"]
                .iter()
                .any(|end| own.ends_with(end.as_bytes()))
        });
        is_types || (!path.starts_with('.') && self.types.declared.contains(&(to, path)))
    }

    /// True when the import brings only names of types from `to`. The compiler takes it away, also
    /// without the word `type` (<https://www.typescriptlang.org/tsconfig/#verbatimModuleSyntax>).
    fn is_of_types(&self, record: &FileRecord, import: &Import, to: FileId) -> bool {
        let names = import.names.of(&record.import_names);
        let mut all = names.iter();
        !names.is_empty() && all.all(|own| self.types.only.contains(&(to, own.name)))
    }

    /// The module of a file. `None` for one that is not read, and for a test of Go: its package can
    /// import what imports the package that it tests.
    pub(super) fn module(&self, file: FileId) -> Option<u32> {
        self.module_of.get(file.index()).copied().flatten()
    }

    /// How many numbers there are.
    pub(super) fn count(&self) -> u32 {
        u32::try_from(self.module_of.len()).unwrap_or(u32::MAX)
    }

    /// The modules, rising.
    pub(super) fn modules(&self) -> impl Iterator<Item = u32> + '_ {
        let all = (0..).zip(&self.module_of);
        all.filter_map(|(file, module)| (*module == Some(file)).then_some(file))
    }

    pub(super) fn records(&self) -> impl Iterator<Item = &'a FileRecord> + 'a {
        self.project.records().iter().map(|record| &**record)
    }

    pub(super) fn graph(&self) -> Result<Graph, Reason> {
        let pairs: Vec<(u32, u32)> = self.edges.iter().map(|edge| (edge.from, edge.to)).collect();
        Graph::from_edges(self.count(), &pairs)
    }

    /// The graph of who is needed by whom.
    pub(super) fn turned(&self) -> Result<Graph, Reason> {
        let pairs: Vec<(u32, u32)> = self.edges.iter().map(|edge| (edge.to, edge.from)).collect();
        Graph::from_edges(self.count(), &pairs)
    }

    pub(super) fn file(&self, module: u32) -> Option<&'a SourceFile> {
        self.project.sources().file(FileId(module))
    }

    /// True for a module that only tests use.
    pub(super) fn is_test(&self, module: u32) -> bool {
        self.file(module)
            .is_some_and(|file| file.class == PathClass::Test)
    }

    /// The path of a module: of the file, or of the folder in Go.
    pub(super) fn path(&self, module: u32) -> Option<&'a Path> {
        self.file(module).map(path_of)
    }

    /// The module as a place.
    pub(super) fn place(&self, module: u32) -> Place {
        let path = self.file(module).map(|file| match file.language {
            Some(SourceLanguage::Go) => Arc::from(path_of(file)),
            _ => Arc::clone(&file.path),
        });
        Place {
            path,
            ..Place::project()
        }
    }

    /// The line of an import.
    pub(super) fn line(&self, edge: Edge) -> Place {
        let record = self.project.record(edge.file);
        let line = match edge.at {
            At::Row(row) => record.and_then(|own| Some(own.imports.get(row as usize)?.line)),
            At::Line(line) => Some(line),
        };
        match (self.project.sources().file(edge.file), line) {
            (Some(file), Some(line)) => Place::lines(&file.path, LineRange::one(line)),
            _ => Place::project(),
        }
    }
}

/// What the files of TypeScript only tell the compiler.
struct Types<'a> {
    /// The names that are an interface or another name for a type, and no value as well.
    only: HashSet<(FileId, NameId)>,
    /// The names in `declare module "a"`, without their marks.
    declared: HashSet<(FileId, &'a str)>,
}

impl<'a> Types<'a> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        let (mut only, mut declared) = (HashSet::new(), HashSet::new());
        for record in project.records() {
            if !matches!(
                record.language,
                SourceLanguage::TypeScript | SourceLanguage::Script
            ) {
                continue;
            }
            work.draw(1 + record.items.len() as u64)?;
            let forms = record.types.iter();
            let forms =
                forms.filter(|own| matches!(own.form, TypeForm::Interface | TypeForm::Alias));
            let types: HashSet<u32> = forms.map(|own| own.item).collect();
            let mut values = BTreeSet::new();
            for (row, item) in (0..).zip(&record.items) {
                if item.owner.is_some() {
                    continue;
                }
                if types.contains(&row) {
                    only.insert((record.file, item.name));
                } else {
                    values.insert(item.name);
                }
                if item.kind == ItemKind::Module {
                    let name = project.name(item.name);
                    declared.insert((record.file, name.trim_matches(['"', '\''])));
                }
            }
            for name in values {
                only.remove(&(record.file, name));
            }
        }
        Ok(Self { only, declared })
    }
}

/// What the module of a file is called.
pub(super) fn path_of(file: &SourceFile) -> &Path {
    match file.language {
        Some(SourceLanguage::Go) => file.path.parent().unwrap_or(Path::new("")),
        Some(_) | None => &file.path,
    }
}

fn modules(project: &Project) -> Vec<Option<u32>> {
    let sources = project.sources();
    let mut modules = vec![None; sources.files.len()];
    let mut folders: HashMap<&Path, u32> = HashMap::new();
    for record in project.records() {
        let (id, file) = (record.file, sources.file(record.file));
        let Some((file, module)) = file.zip(modules.get_mut(id.index())) else {
            continue;
        };
        *module = match record.language {
            SourceLanguage::Go if file.class == PathClass::Test || file.is_go_test() => None,
            SourceLanguage::Go => Some(*folders.entry(path_of(file)).or_insert(id.0)),
            SourceLanguage::Rust
            | SourceLanguage::Python
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => Some(id.0),
        };
    }
    modules
}
