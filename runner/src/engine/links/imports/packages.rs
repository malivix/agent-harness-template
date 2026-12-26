//! The `Packages` type.

use std::collections::HashMap;

use super::super::super::facts::SourceLanguage;
use super::super::super::{DependencyKind, ProjectSettings, SourcePackage};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Family {
    Rust,
    Python,
    /// TypeScript and JavaScript.
    Script,
    Go,
}

impl Family {
    fn of(language: SourceLanguage) -> Self {
        match language {
            SourceLanguage::Rust => Self::Rust,
            SourceLanguage::Python => Self::Python,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                Self::Script
            }
            SourceLanguage::Go => Self::Go,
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
    /// The own name of each package that one may import, by the name in the import and by whether a
    /// build script asks.
    needed: HashMap<(u32, &'a str, bool), &'a str>,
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
        };
        for (number, package) in (0_u32..).zip(all) {
            let family = Family::of(package.language);
            let entry = own.by_name.entry((family, &package.name));
            entry.and_modify(|kept| *kept = NONE).or_insert(number);
            let folder = places.folder_at(&package.folder);
            own.folders.push(folder);
            if let Some(folder) = folder {
                own.around[family.index()][folder as usize] = number;
            }
            let needs = package.dependencies.iter();
            own.needed.extend(needs.map(|need| {
                let is_build = need.kind == DependencyKind::Build;
                (
                    (number, need.name.as_str(), is_build),
                    need.package.as_str(),
                )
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

    /// The own name of the package that an import in `folder` calls `name`, when a manifest that
    /// counts there depends on it. Only a build script sees what is needed to build.
    pub(super) fn needs(
        &self,
        places: &Places<'_>,
        family: Family,
        (folder, is_build): (u32, bool),
        name: &str,
    ) -> Option<&'a str> {
        let mut next = self.around(family, folder);
        while let Some(number) = next {
            if let Some(package) = self.needed.get(&(number, name, is_build)) {
                return Some(package);
            }
            if !family.sees_above() {
                return None;
            }
            let above = self.folder(number).and_then(|own| places.above(own));
            next = above.and_then(|above| self.around(family, above));
        }
        None
    }
}
