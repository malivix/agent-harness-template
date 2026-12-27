//! The `Packages` type.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::super::super::facts::SourceLanguage;
use super::super::super::{Dependency, DependencyKind, ProjectSettings, SourcePackage};
use super::places::Places;

/// How many things have a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Named<T> {
    /// None.
    #[default]
    No,
    /// This one.
    One(T),
    /// Several, so it is not known which one is meant.
    Several,
}

impl<T> Named<T> {
    /// The only one.
    pub(super) fn only(self) -> Option<T> {
        match self {
            Self::One(thing) => Some(thing),
            Self::No | Self::Several => None,
        }
    }
}

const NONE: u32 = u32::MAX;

/// Languages that import each other's packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Family {
    Rust,
    Python,
    /// TypeScript and JavaScript.
    Script,
    Go,
}

impl Family {
    pub(crate) const ALL: [Self; 4] = [Self::Rust, Self::Python, Self::Script, Self::Go];

    pub(crate) fn of(language: SourceLanguage) -> Self {
        match language {
            SourceLanguage::Rust => Self::Rust,
            SourceLanguage::Python => Self::Python,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                Self::Script
            }
            SourceLanguage::Go => Self::Go,
        }
    }

    /// The family that a manifest belongs to, by its name. `None` for all.
    fn of_manifest(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        match name {
            "Cargo.toml" => Some(Self::Rust),
            "go.mod" => Some(Self::Go),
            "package.json" => Some(Self::Script),
            "pyproject.toml" | "setup.cfg" | "setup.py" => Some(Self::Python),
            // A list for pip.
            _ => {
                let ending = path.extension()?.to_str()?;
                matches!(ending, "in" | "txt").then_some(Self::Python)
            }
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Rust => 0,
            Self::Python => 1,
            Self::Script => 2,
            Self::Go => 3,
        }
    }

    /// A package also sees what the ones above it depend on. In JavaScript that is the rule: Node
    /// looks into `node_modules` of each folder above. A Python workspace shares one environment.
    /// Cargo and Go read only the manifest of the package itself.
    fn sees_above(self) -> bool {
        matches!(self, Self::Python | Self::Script)
    }
}

/// What the manifests say, by name and by folder.
pub(super) struct Packages<'a> {
    all: &'a [SourcePackage],
    /// `NONE` for a name that several packages have.
    by_name: HashMap<(Family, &'a str), u32>,
    /// For each family, the package around each folder.
    around: [Vec<u32>; 4],
    /// The folder of each package, when a file stands below it.
    folders: Vec<Option<u32>>,
    /// What each package may import, by the name in the import and by whether a build script asks.
    needed: HashMap<(u32, &'a str, bool), &'a Dependency>,
    /// The first word of each dependency with more words: `google` for `google_cloud_storage`.
    parts: HashSet<(u32, &'a str)>,
    /// For each family: a manifest was not read, so a name that none has may still be one of ours.
    has_gaps: [bool; 4],
    /// The folders with a `tsconfig.json` that was not read in full. What it calls by other names
    /// counts only for the files below.
    open_configs: HashSet<u32>,
}

impl<'a> Packages<'a> {
    pub(super) fn new(settings: &'a ProjectSettings, places: &Places<'_>) -> Self {
        let all = &settings.packages;
        let mut own = Self {
            all,
            by_name: HashMap::new(),
            around: std::array::from_fn(|_| vec![NONE; places.len()]),
            folders: Vec::with_capacity(all.len()),
            needed: HashMap::new(),
            parts: HashSet::new(),
            has_gaps: [false; 4],
            open_configs: HashSet::new(),
        };
        for gap in &settings.gaps {
            let name = gap.path.file_name();
            if name.is_some_and(|name| name == "tsconfig.json" || name == "jsconfig.json") {
                let folder = gap.path.parent().and_then(|at| places.folder_at(at));
                own.open_configs.extend(folder);
                continue;
            }
            match Family::of_manifest(&gap.path) {
                Some(family) => own.has_gaps[family.index()] = true,
                None => own.has_gaps = [true; 4],
            }
        }
        for (number, package) in (0_u32..).zip(all) {
            let family = Family::of(package.language);
            let entry = own.by_name.entry((family, &package.name));
            entry.and_modify(|kept| *kept = NONE).or_insert(number);
            let folder = places.folder_at(&package.folder);
            own.folders.push(folder);
            if let Some(folder) = folder {
                own.around[family.index()][folder as usize] = number;
            }
            let names = package.dependencies.iter().map(|need| &need.name);
            let parts = names.filter_map(|name| Some((number, name.split_once('_')?.0)));
            own.parts.extend(parts);
            let needs = package.dependencies.iter();
            own.needed.extend(needs.map(|need| {
                let is_build = need.kind == DependencyKind::Build;
                ((number, need.name.as_str(), is_build), need)
            }));
        }
        // A folder has a larger number than the one above, so that one is done already.
        for around in &mut own.around {
            for folder in 0..places.len() {
                let number = u32::try_from(folder).unwrap_or(NONE);
                if around[folder] == NONE
                    && let Some(above) = places.above(number)
                {
                    around[folder] = around[above as usize];
                }
            }
        }
        own
    }

    pub(super) fn get(&self, number: u32) -> Option<&'a SourcePackage> {
        self.all.get(number as usize)
    }

    /// All packages of a family with their numbers.
    pub(super) fn of(&self, family: Family) -> impl Iterator<Item = (u32, &'a SourcePackage)> {
        let all = (0_u32..).zip(self.all);
        all.filter(move |(_, package)| Family::of(package.language) == family)
    }

    /// The folder of a package.
    pub(super) fn folder(&self, number: u32) -> Option<u32> {
        self.folders.get(number as usize).copied().flatten()
    }

    /// The package around a folder.
    pub(super) fn around(&self, family: Family, folder: u32) -> Option<u32> {
        let number = *self.around[family.index()].get(folder as usize)?;
        (number != NONE).then_some(number)
    }

    /// The package with this name, seen from `folder`. When several have the name, the one
    /// around `folder` counts.
    pub(super) fn named(&self, family: Family, name: &str, folder: u32) -> Named<u32> {
        let Some(&number) = self.by_name.get(&(family, name)) else {
            return Named::No;
        };
        if number != NONE {
            return Named::One(number);
        }
        let own = self.around(family, folder);
        let own = own.filter(|&own| self.get(own).is_some_and(|package| package.name == name));
        own.map_or(Named::Several, Named::One)
    }

    /// The package of this project that a dependency means, seen from `folder`.
    pub(super) fn meant(&self, family: Family, need: &Dependency, folder: u32) -> Named<u32> {
        let name = need.package.as_deref();
        name.map_or(Named::No, |name| self.named(family, name, folder))
    }

    /// True when a manifest of this family was not read.
    pub(super) fn has_gaps(&self, family: Family) -> bool {
        self.has_gaps[family.index()]
    }

    /// True when a `tsconfig.json` around `folder` was not read in full.
    pub(super) fn has_open_config(&self, places: &Places<'_>, folder: u32) -> bool {
        let mut around = std::iter::successors(Some(folder), |&at| places.above(at));
        !self.open_configs.is_empty() && around.any(|at| self.open_configs.contains(&at))
    }

    /// The dependency that an import in `folder` calls `name`, when a manifest that counts there
    /// has it. Only a build script sees what is needed to build.
    pub(super) fn needs(
        &self,
        places: &Places<'_>,
        family: Family,
        (folder, is_build): (u32, bool),
        name: &str,
    ) -> Option<&'a Dependency> {
        let mut seen = self.seen(places, family, folder);
        seen.find_map(|number| self.needed.get(&(number, name, is_build)).copied())
    }

    /// True when `first` is the first word of a dependency there.
    pub(super) fn needs_part(
        &self,
        places: &Places<'_>,
        family: Family,
        folder: u32,
        first: &str,
    ) -> bool {
        let mut seen = self.seen(places, family, folder);
        seen.any(|number| self.parts.contains(&(number, first)))
    }

    /// The packages whose dependencies count in `folder`, the nearest first.
    fn seen(&self, places: &Places<'_>, family: Family, folder: u32) -> impl Iterator<Item = u32> {
        std::iter::successors(self.around(family, folder), move |&number| {
            let own = self.folder(number).filter(|_| family.sees_above())?;
            self.around(family, places.above(own)?)
        })
    }
}
