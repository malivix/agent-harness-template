//! What the manifests and lock files of one side know about a package.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::names::{Fit, Import, Names, has_known_modules, has_known_package, is_of_host};
use crate::engine::Family;
use crate::engine::facts::{SideSet, SourceSet};
use crate::formats::{DependencyKind, FormatKind, Formats, Manifest, ManifestKind};

/// Files that name packages as well and that no reader knows. With one around a file nobody can say
/// that a package is not named.
pub(super) const OTHERS: [(&str, Family); 7] = [
    ("deno.json", Family::Script),
    ("deno.jsonc", Family::Script),
    ("import_map.json", Family::Script),
    ("Pipfile", Family::Python),
    ("environment.yml", Family::Python),
    ("environment.yaml", Family::Python),
    ("pixi.toml", Family::Python),
];

/// What is known about an import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Known {
    /// A manifest around the file names the package.
    Declared,
    /// Only a lock file does: it came with another package.
    Locked,
    /// Everything was read, and nothing names it.
    Nowhere,
    /// No manifest around the file names it, and there is no lock to ask.
    NotDeclared,
    /// As one of these two, but a package that a manifest names may bring it under another name, or
    /// the program around the code does.
    Doubtful,
    /// Nobody can say.
    Unclear,
}

/// Something about a folder, for the packages of one family.
type Spot<'a> = (Family, &'a Path);

/// A manifest and all names in it.
type Speaking<'a> = (&'a Manifest, Names);

/// The manifests and locks of one side.
pub(super) struct Packages<'a> {
    manifests: BTreeMap<Family, Vec<&'a Manifest>>,
    /// The manifests that speak for the code of a folder, with the names in them.
    speaking: BTreeMap<Spot<'a>, Vec<Speaking<'a>>>,
    /// The names in the locks of a folder.
    locked: BTreeMap<Spot<'a>, Vec<Names>>,
    /// The folders with a list of packages that was not read in full.
    open: BTreeSet<Spot<'a>>,
    /// The folders with a package of Python that no import fits.
    silent: BTreeSet<Spot<'a>>,
    /// The folders with a lock that was not read in full.
    open_locks: BTreeSet<Spot<'a>>,
}

impl<'a> Packages<'a> {
    pub(super) fn new(formats: &'a Formats, sources: &'a SourceSet, side: SideSet) -> Self {
        let files = sources.files.iter().filter(|file| file.side.has(side));
        let others = files.filter_map(|file| {
            let name = file.path.file_name()?;
            let (_, family) = OTHERS.iter().find(|(other, _)| name == *other)?;
            Some((*family, file.path.parent()?))
        });
        let unread = |kind| {
            let gaps = formats.gaps.iter();
            let gaps = gaps.filter(move |gap| FormatKind::of(&gap.path) == Some(kind));
            gaps.filter_map(|gap| Some((family_of(&gap.path)?, gap.path.parent()?)))
        };
        let mut packages = Self {
            manifests: BTreeMap::new(),
            speaking: BTreeMap::new(),
            locked: BTreeMap::new(),
            open: others.chain(unread(FormatKind::Manifest)).collect(),
            silent: BTreeSet::new(),
            open_locks: unread(FormatKind::Lock).collect(),
        };
        for own in &formats.manifests {
            let family = match own.kind {
                ManifestKind::Cargo => Family::Rust,
                ManifestKind::GoModule => Family::Go,
                ManifestKind::Npm => Family::Script,
                ManifestKind::Python => Family::Python,
            };
            packages.manifests.entry(family).or_default().push(own);
            let speaking = packages.speaking.entry((family, root_of(own))).or_default();
            speaking.push((own, names_of(family, own)));
        }
        for lock in &formats.locks {
            let folder = lock.path.parent().unwrap_or(Path::new(""));
            if let Some(family) = family_of(&lock.path) {
                let names = lock.packages.iter().map(|own| own.name.as_str());
                let names = Names::of_packages(family, names);
                let locks = packages.locked.entry((family, folder)).or_default();
                locks.push(names);
            }
        }
        packages
    }

    /// Marks each manifest of Python with a package for the program that no import fits. That one
    /// may bring a module of any name, so nobody can say that its manifest does not name a module.
    pub(super) fn hear(&mut self, imports: &Names) {
        let all = self.manifests(Family::Python);
        let ours = all.iter().filter_map(|own| own.name.as_deref());
        let ours = Names::of_packages(Family::Python, ours);
        let mut silent: BTreeMap<&str, bool> = BTreeMap::new();
        for own in all {
            let mut needs = own.dependencies.iter().filter(|need| {
                matches!(need.kind, DependencyKind::Normal | DependencyKind::Optional)
            });
            if needs.any(|need| {
                *silent.entry(&need.name).or_insert_with(|| {
                    !has_known_modules(&need.name)
                        && imports.fit_package(&need.name) == Fit::No
                        && ours.fit_import(&need.name) != Fit::Yes
                })
            }) {
                self.silent.insert((Family::Python, root_of(own)));
            }
        }
    }

    /// The manifests of a family.
    pub(super) fn manifests(&self, family: Family) -> Vec<&'a Manifest> {
        self.manifests.get(&family).cloned().unwrap_or_default()
    }

    /// The nearest manifest around a file.
    pub(super) fn around(&self, family: Family, file: &Path) -> Option<&'a Manifest> {
        let mut all = file.ancestors();
        let nearest = all.find_map(|folder| self.speaking.get(&(family, folder)))?;
        nearest.last().map(|(own, _)| *own)
    }

    /// The nearest folder about which something is known. All files with the same one get the same
    /// answers.
    pub(super) fn home(&self, family: Family, file: &'a Path) -> &'a Path {
        let is_home = |folder: &&Path| {
            let spot = (family, *folder);
            let lists = [&self.open, &self.open_locks];
            self.speaking.contains_key(&spot)
                || self.locked.contains_key(&spot)
                || lists.iter().any(|own| own.contains(&spot))
        };
        let mut around = file.ancestors().skip(1);
        around.find(is_home).unwrap_or(Path::new(""))
    }

    /// What is known about `import` in the files of `folder`. Every manifest around it counts: Node
    /// looks in all folders above, and the lists of pip often stand beside each other. Go takes only
    /// the nearest one.
    pub(super) fn of(&self, family: Family, folder: &Path, import: &str) -> Known {
        let spots = || folder.ancestors().map(|folder| (family, folder));
        let around = spots().filter_map(|spot| self.speaking.get(&spot));
        let count = if family == Family::Go { 1 } else { usize::MAX };
        let around = around.take(count).flatten();
        let asked = Import::new(family, import);
        let Some(declared) = around.map(|(_, names)| names.fit(&asked)).max() else {
            return Known::Unclear;
        };
        if declared == Fit::Yes {
            return Known::Declared;
        }
        // A lock in another folder is that of another program.
        let locks = spots().filter_map(|spot| self.locked.get(&spot)).flatten();
        let locked = locks.map(|names| names.fit(&asked)).max();
        let is_alike = declared == Fit::Maybe || locked == Some(Fit::Maybe);
        if is_alike || spots().any(|spot| self.open.contains(&spot)) {
            return Known::Unclear;
        }
        // `go.mod` names all modules of the build itself.
        if family == Family::Go {
            return Known::Nowhere;
        }
        if locked == Some(Fit::Yes) {
            return Known::Locked;
        }
        let is_silent = || spots().any(|spot| self.silent.contains(&spot));
        if is_of_host(family, import) || (!has_known_package(import) && is_silent()) {
            return Known::Doubtful;
        }
        if locked.is_none() || spots().any(|spot| self.open_locks.contains(&spot)) {
            Known::NotDeclared
        } else {
            Known::Nowhere
        }
    }
}

/// All names that a manifest declares, its own among them.
fn names_of(family: Family, own: &Manifest) -> Names {
    let shared = own.shared.iter().flat_map(|shared| &shared.dependencies);
    let lists = own.dependencies.iter().chain(&own.indirect).chain(shared);
    let renamed = own.renamed.iter().map(|(_, name)| name.as_str());
    let names = lists.map(|need| need.name.as_str());
    Names::of_packages(family, names.chain(renamed).chain(own.name.as_deref()))
}

/// The folder whose code a manifest speaks for. Lists for pip can stand in a folder of their own.
fn root_of(manifest: &Manifest) -> &Path {
    let folder = manifest.folder();
    if folder.ends_with("requirements") {
        folder.parent().unwrap_or(folder)
    } else {
        folder
    }
}

/// The family of a manifest or a lock.
pub(super) fn family_of(path: &Path) -> Option<Family> {
    Some(match path.file_name()?.to_str()? {
        "Cargo.toml" | "Cargo.lock" => Family::Rust,
        "go.mod" | "go.sum" => Family::Go,
        "package.json" | "package-lock.json" | "pnpm-lock.yaml" | "yarn.lock" => Family::Script,
        _ => Family::Python,
    })
}
