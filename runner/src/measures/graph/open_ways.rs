//! Where an import without a clear target, or a file that was not read, can hide a way between two
//! modules.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::side::{Counted, Side, path_of};
use super::twins::Twins;
use crate::engine::answer::{Gap, LineRange, Place, Reason};
use crate::engine::facts::{NameId, PathClass, SideSet, SourceFile, SourceLanguage};
use crate::engine::{Graph, Project, Work};
use crate::measures::View;
use crate::measures::meaning::{ENTRIES, Meaning};
use crate::measures::unread::Unread;

/// What an open way rests on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    /// A part or a target that was not read.
    Unread,
    /// A call that loads a module whose name only the program knows. It can be any other one.
    Computed,
    /// The path in an import.
    Path(NameId),
}

/// The open ways of a module, each with its first place.
type Ways = BTreeMap<Way, Gap>;

/// The modules of one side from which a way can lead that nobody sees.
pub(super) struct OpenWays {
    of: BTreeMap<u32, Ways>,
    /// The sides of each part that was not read, and of each file with a computed import. What such
    /// an import means can stand anywhere in its file.
    sides: BTreeMap<u32, Vec<SideSet>>,
    /// The files without any record, by the path of their module.
    unread: HashMap<PathBuf, Gap>,
    /// The folders whose `package.json` was not read. It can name any file below as the first one.
    folders: HashSet<PathBuf>,
}

impl OpenWays {
    pub(super) fn new<'a>(
        side: &Side<'a>,
        (project, at): (&'a Project, SideSet),
        view: &View<'a>,
    ) -> Result<Self, Reason> {
        let manifests = project.settings().gaps.iter();
        let manifests = manifests.filter(|gap| gap.path.ends_with("package.json"));
        let folders = manifests.filter_map(|gap| Some(gap.path.parent()?.to_path_buf()));
        let mut own = Self {
            of: BTreeMap::new(),
            sides: BTreeMap::new(),
            unread: HashMap::new(),
            folders: folders.collect(),
        };
        let graph = project.imports(view.work())?;
        view.work()
            .draw(1 + (graph.unresolved.len() + graph.edges.len() + graph.loaded.len()) as u64)?;
        for open in &graph.unresolved {
            let record = project.record(open.from);
            let import = record.and_then(|record| {
                let import = record.imports.get(open.import as usize)?;
                let edge = (import.kind, import.hands_on);
                Side::may_count(record.language, import, edge, Counted::AtLoad).then_some(import)
            });
            if let Some((import, module)) = import.zip(side.module(open.from)) {
                let ways = own.of.entry(module).or_default();
                ways.entry(Way::Path(import.path))
                    .or_insert_with(|| open.gap(project));
            }
        }
        for load in graph.loaded.iter().filter(|load| load.to.is_none()) {
            let file = project.sources().file(load.from);
            let Some((file, module)) = file.zip(side.module(load.from)) else {
                continue;
            };
            let way = load.path.map_or(Way::Computed, Way::Path);
            let place = Place::lines(&file.path, LineRange::one(load.line));
            let ways = own.of.entry(module).or_default();
            ways.entry(way)
                .or_insert_with(|| place.gap(Reason::UnclearLink));
            if way == Way::Computed {
                own.sides.entry(module).or_default().push(file.side);
            }
        }
        let parts = Unread::of(view, (project, at), |_| true)?;
        let mut whole: HashMap<&OsStr, &Unread<'_>> = HashMap::new();
        for part in &parts {
            whole.insert(part.file.path.as_os_str(), part);
        }
        let mut add = |module: u32, part: &Unread<'_>| {
            let ways = own.of.entry(module).or_default();
            ways.entry(Way::Unread).or_insert_with(|| part.gap.clone());
            own.sides.entry(module).or_default().push(part.file.side);
        };
        if parts.is_empty() {
            return Ok(own);
        }
        // The hash of a path takes it apart, and that of its text does not.
        let modules = side.modules();
        let modules: HashMap<&OsStr, u32> = modules
            .filter_map(|module| Some((side.path(module)?.as_os_str(), module)))
            .collect();
        let records = side.records();
        let files = records.filter_map(|record| project.sources().file(record.file));
        let read: HashSet<&OsStr> = files.map(|file| file.path.as_os_str()).collect();
        for part in parts.iter().filter(|part| is_of_module(part.file)) {
            let path = path_of(part.file);
            if let Some(module) = modules.get(path.as_os_str()) {
                add(*module, part);
            }
            if !read.contains(part.file.path.as_os_str()) {
                own.unread.insert(path.to_path_buf(), part.gap.clone());
            }
        }
        // A file without a record is no module, so the ways over it end at those that import it.
        for edge in &graph.edges {
            let to = project.sources().file(edge.to);
            let part = to.and_then(|to| whole.get(to.path.as_os_str()));
            let part = part.filter(|_| project.record(edge.to).is_none());
            if let Some((part, module)) = part.zip(side.module(edge.from)) {
                add(module, part);
            }
        }
        Ok(own)
    }

    /// What was not read of the module at `path`, when it has no record at all.
    pub(super) fn unread(&self, path: &Path) -> Option<&Gap> {
        self.unread.get(path)
    }

    /// One gap for each open way.
    pub(super) fn gaps(&self) -> impl Iterator<Item = &Gap> {
        self.of.values().flat_map(BTreeMap::values)
    }

    /// The modules with an open way that did not stand at `base` with the same words and the same
    /// meaning. `side` is the one of these ways, and `at` the position of the base.
    pub(super) fn new_since(
        &self,
        side: &Side<'_>,
        (base, twins): (&Self, &Twins),
        (at, meaning): (usize, &Meaning<'_>),
    ) -> BTreeSet<u32> {
        let is_kept = meaning.is_kept();
        let means_the_same = |way: &Way| match way {
            Way::Path(path) => is_kept && !meaning.has_moved(side.name(*path)),
            Way::Unread | Way::Computed => true,
        };
        let new = self.of.iter().filter(|(module, ways)| {
            let before = twins.of(**module).and_then(|twin| base.of.get(&twin));
            let is_same = before.is_some_and(|own| {
                let mut ways = ways.keys();
                ways.all(|way| own.contains_key(way) && means_the_same(way))
            });
            let mut sides = self.sides.get(module).into_iter().flatten();
            !is_same || sides.any(|stands| !stands.has(SideSet::base(at)))
        });
        new.map(|(module, _)| *module).collect()
    }

    /// The first open way that can lead from `from` to `to`, when no certain one does.
    ///
    /// An open import leads to a file with its last name, or to the first file of a folder or a
    /// package, and never from there to a test with another name.
    pub(super) fn between(
        &self,
        side: &Side<'_>,
        [graph, turned]: [&Graph; 2],
        (from, to): (&[u32], &[u32]),
        work: &Work,
    ) -> Result<Option<&Gap>, Reason> {
        if self.of.is_empty() {
            return Ok(None);
        }
        let ends = turned.reach_from(to, work)?;
        let mut names: HashSet<&str> = HashSet::new();
        let mut has_entry = false;
        let mut has_other = false;
        for module in ends.iter() {
            let stem = side.path(module).and_then(Path::file_stem);
            let stem = stem.and_then(|stem| stem.to_str()).unwrap_or_default();
            // `a.test.ts` is `./a.test` in an import.
            names.insert(stem);
            has_entry |= ENTRIES.contains(&stem);
            has_other |= !side.is_test(module);
            let above = side.path(module).into_iter().flat_map(Path::ancestors);
            let above = above.filter(|own| self.folders.contains(*own));
            names.extend(above.filter_map(|own| own.file_name()?.to_str()));
        }
        let some: Vec<u32> = ends.iter().take(2).collect();
        for module in graph.reach_from(from, work)?.iter() {
            for (way, gap) in self.of.get(&module).into_iter().flatten() {
                let path = match way {
                    Way::Unread => return Ok(Some(gap)),
                    // A module that nothing else leads to is in no circle.
                    Way::Computed if some.iter().any(|end| *end != module) => {
                        return Ok(Some(gap));
                    }
                    Way::Computed => continue,
                    Way::Path(path) => path,
                };
                let path = side.name(*path);
                let last = path.rsplit(['/', '.', ':']).next().unwrap_or(path);
                let file = path.rsplit('/').next().unwrap_or(path);
                let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
                let is_near = path.starts_with('.');
                let is_named = [last, file, stem].iter().any(|own| names.contains(own));
                if is_named || has_entry || (has_other && !is_near) {
                    return Ok(Some(gap));
                }
            }
        }
        Ok(None)
    }
}

/// False for a test of Go, which is in no module.
fn is_of_module(file: &SourceFile) -> bool {
    let is_go = file.language == Some(SourceLanguage::Go);
    !(is_go && (file.class == PathClass::Test || file.is_go_test()))
}
