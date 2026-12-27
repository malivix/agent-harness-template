//! Imports of Python.

use std::collections::{HashMap, HashSet};

use super::super::super::answer::Reason;
use super::super::super::facts::{FileId, FileRecord, Import, SourceLanguage};
use super::super::super::{ProjectSettings, Work};
use super::bound_names::Kinds;
use super::packages::{Family, Named};
use super::places::{ROOT, Spot};
use super::rust_scopes::TOP;
use super::standard::STANDARD;
use super::{EDGE_STEPS, Found, Tables, Target};

/// A module or package that a name leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Module {
    /// Its file: `a.py`, or `__init__.py` of a package. `None` for a folder without one, which is
    /// a namespace package (<https://peps.python.org/pep-0420/>).
    file: Option<Spot>,
    /// Where its own modules stand. `None` for a plain module.
    folder: Option<u32>,
}

/// The search for the file behind an `import`.
///
/// Python looks through a list of folders that is known only when a program runs. Here it is, in
/// this order: the folder that the test runner or the program puts first, the source folders of
/// the same package, and all others with the root. Two hits in one group are a doubt.
///
/// `import a.b` also runs `a/__init__.py`. That gives no edge: nearly every package with imports
/// in its `__init__.py` would become one cycle.
pub(super) struct Python<'a> {
    tables: &'a Tables<'a>,
    /// Which search folders hold a module or package with this name.
    tops: HashMap<&'a str, Vec<u32>>,
    /// All modules and packages of the project, wherever they stand, and how the project calls
    /// itself. None of them is taken for a package from outside.
    names: HashSet<&'a str>,
    /// The folders with code in them or below. Each can be a package, also without an
    /// `__init__.py`.
    with_code: HashSet<u32>,
    /// Their names.
    folders: HashSet<&'a str>,
}

/// What a call with the name of a module loads.
#[derive(Clone, Copy, Debug)]
pub(super) enum Loaded {
    File(FileId),
    /// Nobody can say which file it is.
    Unclear,
    /// No file of the project.
    Nothing,
}

impl<'a> Python<'a> {
    pub(super) fn new(tables: &'a Tables<'a>, settings: &ProjectSettings) -> Self {
        let places = &tables.places;
        let own = settings.source_folders.iter();
        let mut search: HashSet<u32> = own.filter_map(|path| places.folder_at(path)).collect();
        let packages = || tables.packages.of(Family::Python);
        search.extend(packages().filter_map(|(number, _)| tables.packages.folder(number)));
        search.insert(ROOT);
        let mut found = Self {
            tables,
            tops: HashMap::new(),
            names: packages()
                .map(|(_, package)| package.name.as_str())
                .collect(),
            with_code: HashSet::new(),
            folders: HashSet::new(),
        };
        for (file, source) in tables.project.sources().numbered() {
            let stem = source.path.file_stem().and_then(|stem| stem.to_str());
            let (Some(SourceLanguage::Python), Some(stem)) = (source.language, stem) else {
                continue;
            };
            let folder = places.folder_of(file);
            found.add_folders(folder);
            if stem != "__init__" {
                found.add(&search, folder, stem);
            } else if let (Some(above), Ok(name)) = (
                places.above(folder),
                std::str::from_utf8(places.name(folder)),
            ) {
                found.add(&search, above, name);
            }
        }
        found
    }

    /// Adds a folder with code and all around it.
    fn add_folders(&mut self, folder: u32) {
        let places = &self.tables.places;
        let mut next = Some(folder);
        while let Some(at) = next.filter(|&at| self.with_code.insert(at)) {
            self.folders.extend(std::str::from_utf8(places.name(at)));
            next = places.above(at);
        }
    }

    fn add(&mut self, search: &HashSet<u32>, folder: u32, name: &'a str) {
        self.names.insert(name);
        if search.contains(&folder) {
            let folders = self.tops.entry(name).or_default();
            // `a.py` and `a.pyi` are neighbours in the list of files.
            if folders.last() != Some(&folder) {
                folders.push(folder);
            }
        }
    }

    /// Puts the files behind an import into `files`.
    pub(super) fn find(
        &self,
        record: &FileRecord,
        import: &Import,
        files: &mut Vec<FileId>,
        work: &Work,
    ) -> Result<Found, Reason> {
        let path = self.tables.project.name(import.path);
        work.draw(1 + path.len() as u64 / 8)?;
        let folder = self.tables.places.folder_of(record.file);
        let module = if import.level > 0 {
            // One dot is the package of the file, and each other one is a step up
            // (<https://docs.python.org/3/reference/import.html#package-relative-imports>).
            let mut steps = 1..import.level;
            let base = steps.try_fold(folder, |at, _| self.tables.places.above(at));
            let base = base.map(|base| self.package(base));
            let below = base.and_then(|base| self.walk(base, path));
            if below.is_none() {
                return Ok(Found::Inside);
            }
            below
        } else {
            match self.absolute(folder, path) {
                Target::Ours(module) => Some(module),
                Target::Outside => return Ok(Found::Outside(import.path)),
                Target::Inside => return Ok(Found::Inside),
                Target::Nothing => None,
            }
        };
        let mut found = Found::Nothing;
        if let Some(module) = module {
            work.draw(EDGE_STEPS.saturating_mul(u64::from(import.names.len()) + 1))?;
            found = self.names(record, import, module, files);
        }
        if found != Found::Nothing {
            return Ok(found);
        }
        // A folder without a file of its own can be a part of a package from outside.
        let is_inside = import.level > 0 || module.is_some_and(|module| module.file.is_some());
        Ok(if import.level == 0 && self.is_part_needed(folder, path) {
            Found::Outside(import.path)
        } else if is_inside {
            Found::Inside
        } else {
            Found::Nothing
        })
    }

    /// The file that `import_module(path)` loads.
    pub(super) fn load(&self, from: FileId, path: &str, work: &Work) -> Result<Loaded, Reason> {
        work.draw(EDGE_STEPS + path.len() as u64 / 8)?;
        let folder = self.tables.places.folder_of(from);
        Ok(match self.absolute(folder, path) {
            Target::Ours(module) => match module.file {
                Some(spot) if spot.is_sure => Loaded::File(spot.file),
                Some(_) => Loaded::Unclear,
                None => Loaded::Nothing,
            },
            Target::Outside => Loaded::Nothing,
            Target::Inside | Target::Nothing => Loaded::Unclear,
        })
    }

    /// True when only folders have the first name of `path`, and a package such as
    /// `opentelemetry-api` brings a part of it. Python puts both together, and the folders do not
    /// have what the import asks for.
    fn is_part_needed(&self, folder: u32, path: &str) -> bool {
        let first = path.split('.').next().unwrap_or(path);
        let is_folder = self.folders.contains(first) && !self.names.contains(first);
        let (packages, places) = (&self.tables.packages, &self.tables.places);
        is_folder && packages.needs_part(places, Family::Python, folder, first)
    }

    /// The module of an import without dots at its start.
    fn absolute(&self, folder: u32, path: &str) -> Target<Module> {
        let first = path.split('.').next().unwrap_or(path);

        if first.is_empty() {
            return Target::Nothing;
        }
        // They are compiled into the interpreter and come before every folder.
        if matches!(first, "builtins" | "gc" | "marshal" | "sys") {
            return Target::Outside;
        }
        let is_standard = STANDARD.python.contains(first);
        let first_root = self.first_root(folder);
        match self.regular_top(folder, first_root, first) {
            // `types.py` in a search folder hides the standard module in some runs and not in
            // others: it depends on how the program was started.
            Named::One(_) | Named::Several if is_standard => return Target::Inside,
            Named::One(top) => {
                return self.rest(top, path).map_or(Target::Nothing, Target::Ours);
            }
            Named::Several => return Target::Nothing,
            Named::No => {}
        }
        if is_standard || self.is_needed(folder, path) {
            return Target::Outside;
        }
        // A folder without `__init__.py` counts only when no folder of the list has a real module
        // of that name, the standard and the installed ones included (PEP 420).
        let places = &self.tables.places;
        let own = self.tables.packages.around(Family::Python, folder);
        let own = own.and_then(|own| self.tables.packages.folder(own));
        let roots = [Some(first_root), own, Some(ROOT)];
        let mut tops = roots.into_iter().flatten().filter_map(|root| {
            let below = places.below(root, first.as_bytes())?;
            Some(self.package(below))
        });
        let mut has_folder = false;
        let whole = tops.find_map(|top| {
            has_folder = true;
            self.rest(top, path)
        });
        if let Some(module) = whole {
            return Target::Ours(module);
        }
        if let Named::One(top) = self.above(first_root, first) {
            return self.rest(top, path).map_or(Target::Nothing, Target::Ours);
        }
        // With all manifests read, a name that no file of the project has can only be a package,
        // declared or not. Else it may be ours, on a path that only the program knows.
        if has_folder
            || self.tables.packages.has_gaps(Family::Python)
            || self.names.contains(first)
            || self.folders.contains(first)
        {
            return Target::Nothing;
        }
        Target::Outside
    }

    /// The module or folder with code `name` in `first_root` or one of the folders around it. A
    /// program that starts there finds it.
    fn above(&self, first_root: u32, name: &str) -> Named<Module> {
        let places = &self.tables.places;
        let mut found = Named::No;
        let mut next = Some(first_root);
        while let Some(at) = next {
            let package = || {
                let below = places.below(at, name.as_bytes())?;
                self.with_code.contains(&below).then(|| self.package(below))
            };
            if let Some(module) = self.regular(at, name).or_else(package) {
                if found != Named::No {
                    return Named::Several;
                }
                found = Named::One(module);
            }
            next = places.above(at);
        }
        found
    }

    /// True when a manifest names the module or one around it, such as `google.cloud`.
    fn is_needed(&self, folder: u32, path: &str) -> bool {
        let ends = path.match_indices('.').map(|(end, _)| end);
        let mut names = ends.chain([path.len()]).map(|end| &path[..end]);
        let (packages, places) = (&self.tables.packages, &self.tables.places);
        names.any(|name| {
            packages
                .needs(places, Family::Python, (folder, false), name)
                .is_some()
        })
    }

    /// The first folder from here upwards that is no package. Pytest puts it first
    /// (<https://docs.pytest.org/en/stable/explanation/pythonpath.html>), and for a program that is
    /// started by its path it is the folder of the program.
    fn first_root(&self, folder: u32) -> u32 {
        let mut at = folder;
        while self.package(at).file.is_some() {
            let Some(above) = self.tables.places.above(at) else {
                break;
            };
            at = above;
        }
        at
    }

    /// The module or package `name` in the search folders. Two in one group are a doubt.
    fn regular_top(&self, folder: u32, first_root: u32, name: &str) -> Named<Module> {
        if let Some(module) = self.regular(first_root, name) {
            return Named::One(module);
        }
        let packages = &self.tables.packages;
        let own = packages.around(Family::Python, folder);
        let is_near = |&at: &u32| packages.around(Family::Python, at) == own;
        let Some(folders) = self.tops.get(name) else {
            return Named::No;
        };
        let near: Vec<u32> = folders.iter().copied().filter(is_near).collect();
        let group = if near.is_empty() { folders } else { &near };
        match group.as_slice() {
            [only] => self.regular(*only, name).map_or(Named::No, Named::One),
            _ => Named::Several,
        }
    }

    /// Goes down the parts of `path` after the first one.
    fn rest(&self, top: Module, path: &str) -> Option<Module> {
        match path.split_once('.') {
            Some((_, rest)) => self.walk(top, rest),
            None => Some(top),
        }
    }

    fn walk(&self, from: Module, path: &str) -> Option<Module> {
        let mut parts = path.split('.').filter(|part| !part.is_empty());
        parts.try_fold(from, |at, part| self.child(at, part))
    }

    fn child(&self, module: Module, name: &str) -> Option<Module> {
        let folder = module.folder?;
        self.regular(folder, name).or_else(|| {
            let below = self.tables.places.below(folder, name.as_bytes())?;
            Some(self.package(below))
        })
    }

    /// A package with an `__init__.py`, or else a file. In one folder the package comes first, as
    /// in `FileFinder` of `importlib`. A stub `.pyi` counts only when there is no code.
    fn regular(&self, folder: u32, name: &str) -> Option<Module> {
        let places = &self.tables.places;
        let below = places.below(folder, name.as_bytes());
        let package = below.map(|below| self.package(below));
        if let Some(package) = package.filter(|package| package.file.is_some()) {
            return Some(package);
        }
        let file = places
            .file(folder, &format!("{name}.py"))
            .or_else(|| places.file(folder, &format!("{name}.pyi")))?;
        Some(Module {
            file: Some(file),
            folder: None,
        })
    }

    fn package(&self, folder: u32) -> Module {
        let places = &self.tables.places;
        let file = places.file(folder, "__init__.py");
        Module {
            file: file.or_else(|| places.file(folder, "__init__.pyi")),
            folder: Some(folder),
        }
    }

    /// The files for the names of `from module import a, b`. Python takes the attribute `a` of the
    /// module when there is one, and else the module `a` below it
    /// (<https://docs.python.org/3/reference/simple_stmts.html#the-import-statement>).
    fn names(
        &self,
        record: &FileRecord,
        import: &Import,
        module: Module,
        files: &mut Vec<FileId>,
    ) -> Found {
        let project = self.tables.project;
        let names = import.names.of(&record.import_names);
        if names.is_empty() {
            return push(module.file, files);
        }
        for name in names {
            let text = project.name(name.name);
            let child = self.child(module, text).filter(|_| text != "*");
            let spot = match child.and_then(|child| child.file) {
                Some(below) if !self.has_attribute(module, text) => Some(below),
                _ => module.file,
            };
            if push(spot, files) == Found::Nothing {
                return Found::Nothing;
            }
        }
        Found::Files
    }

    /// True when the file of a package binds `name` to something else than its own module `name`.
    fn has_attribute(&self, module: Module, name: &str) -> bool {
        let Some(file) = module.file.map(|spot| spot.file) else {
            return false;
        };
        let project = self.tables.project;
        let Some(bound) = self.tables.names.get(file, TOP, name) else {
            return false;
        };
        let rows = project.record(file).map(|record| &record.imports);
        let row = bound.import.and_then(|row| rows?.get(row as usize));
        // `from . import name` in the package binds the module itself.
        let is_module = row.is_some_and(|row| row.level == 1 && project.name(row.path).is_empty());
        bound.kinds.has_any(Kinds::ITEM) || !is_module
    }
}

fn push(spot: Option<Spot>, files: &mut Vec<FileId>) -> Found {
    match spot {
        Some(spot) if spot.is_sure => {
            files.push(spot.file);
            Found::Files
        }
        _ => Found::Nothing,
    }
}
