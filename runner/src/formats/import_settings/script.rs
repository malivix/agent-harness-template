//! Packages of JavaScript and TypeScript: where they start, and the names for paths in them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::super::manifest::{PathName, TargetKind};
use super::super::{Formats, Manifest, ManifestKind};
use super::{Files, below, is_script_config};
use crate::counted;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::SourceLanguage;
use crate::engine::{EntryKind, ImportAlias, PackageEntry, ProjectSettings, SourcePackage};

/// The most rows that the names of all packages may take in all folders together.
const MOST_ALIASES: usize = 1_000_000;

/// The most comparisons of a name with one that has a `*`. Real projects have few of those.
const MOST_COMPARISONS: usize = 50_000_000;

/// Names of packages here that mean another one in an import: a manifest wants a version that the
/// package here does not have, and none takes it from its folder. Such a one is most often made for
/// a test.
pub(super) fn foreign(manifests: &[Manifest]) -> HashSet<&str> {
    let packages = || manifests.iter().filter(|own| own.kind == ManifestKind::Npm);
    let local: HashSet<&str> = packages()
        .flat_map(|own| &own.dependencies)
        .filter(|need| need.is_local)
        .map(|need| need.name.as_str())
        .collect();
    let named = packages().filter_map(|own| Some((own.name.as_deref()?, own.version.as_deref())));
    let versions: HashMap<&str, Option<&str>> = named.collect();
    let needs = packages().flat_map(|own| &own.dependencies);
    let other = needs.filter(|need| {
        let version = versions.get(need.name.as_str());
        version.is_some_and(|version| version.is_some_and(|own| !may_fit(&need.wanted, own)))
    });
    let other = other.map(|need| need.name.as_str());
    other.filter(|name| !local.contains(name)).collect()
}

/// False when `wanted` names one line of versions, such as `^1.2` or `0.3.1`, and `version` is of
/// another one. All other forms may fit.
fn may_fit(wanted: &str, version: &str) -> bool {
    let line = |text: &str| {
        let mut parts = text.split('.').map(|part| part.parse::<u32>().ok());
        let first = parts.next().flatten()?;
        // Below 1.0 the second number counts as the first one does later.
        Some((first, if first == 0 { parts.next()?? } else { 0 }))
    };
    let wanted = wanted.rsplit_once('@').map_or(wanted, |(_, own)| own);
    let is_one = !wanted.contains(['|', ' ', '<', '>']);
    let wanted = line(wanted.trim_start_matches(['^', '~', '=', 'v']));
    !is_one || wanted.is_none() || line(version).is_none_or(|own| Some(own) == wanted)
}

pub(super) fn package(manifest: &Manifest, foreign: &HashSet<&str>) -> SourcePackage {
    let mut package = super::package(manifest, SourceLanguage::JavaScript, str::to_owned);
    if foreign.contains(package.name.as_str()) {
        package.name.clear();
    }
    let entries = manifest.entries.iter().filter_map(|entry| {
        let path = below(manifest.folder(), entry.path.as_deref()?)?;
        Some(PackageEntry {
            path: PathBuf::from(path),
            kind: if entry.kind == TargetKind::Library {
                EntryKind::Library
            } else {
                EntryKind::Program
            },
        })
    });
    // An import never leads to a program, and the search takes the first entry that exists.
    package.entries = entries
        .filter(|entry| entry.kind == EntryKind::Library)
        .collect();
    package
}

/// Adds the names of `tsconfig.json`, of `imports` and of `exports`.
///
/// The search asks only the nearest folder that has aliases. So each such folder gets all that hold
/// there: those of the nearest `tsconfig.json`, those of the nearest `package.json` for itself, and
/// those that all packages have for others. As in TypeScript a name of `tsconfig.json` comes
/// before one of a package.
pub(super) fn add_aliases(
    formats: &Formats,
    files: &Files<'_>,
    foreign: &HashSet<&str>,
    into: &mut ProjectSettings,
) {
    let configs = configs(formats);
    let packages = formats.manifests.iter();
    let mut packages: Vec<&Manifest> = packages
        .filter(|package| package.kind == ManifestKind::Npm)
        .collect();
    let comparisons = packages.iter().map(|package| {
        let names = &package.path_names;
        names.len() * names.iter().filter(|own| own.name.contains('*')).count()
    });
    let mut left = MOST_COMPARISONS.checked_sub(comparisons.sum());
    if left.is_none() {
        packages.clear();
        into.gaps.push(Gap::whole(Reason::WorkLimit));
    }
    let inner: HashMap<&Path, Vec<ImportAlias>> = packages
        .iter()
        .map(|package| (package.folder(), path_names(package, files, '#')))
        .collect();
    let mut shared = shared(&packages, files, foreign);

    let mut folders: HashSet<&Path> = configs.keys().copied().collect();
    // A package without own names ends those of the package around it.
    let has_names = |folder: &Path| inner.get(folder).is_some_and(|found| !found.is_empty());
    let with_names = inner
        .keys()
        .filter(|folder| folder.ancestors().any(has_names));
    folders.extend(with_names.copied());
    folders.insert(Path::new(""));
    if shared.len().saturating_mul(folders.len()) > MOST_ALIASES {
        shared.clear();
        into.gaps.push(Gap::whole(Reason::WorkLimit));
    }
    let mut folders: Vec<&Path> = folders.into_iter().collect();
    folders.sort_unstable();
    for folder in folders {
        let config = folder.ancestors().find_map(|above| configs.get(above));
        let own = folder.ancestors().find_map(|above| inner.get(above));
        let config = config.into_iter().flatten().copied();
        let mut found: Vec<&ImportAlias> = config.chain(own.into_iter().flatten()).collect();
        let before: HashSet<&str> = found.iter().map(|old| old.pattern.as_str()).collect();
        let wide = before
            .iter()
            .filter(|old| **old != "*" && old.contains('*'));
        let wide: Vec<&str> = wide.copied().collect();
        let after = left.and_then(|left| left.checked_sub(wide.len() * shared.len()));
        if left.is_some() && after.is_none() {
            into.gaps.push(Gap::whole(Reason::WorkLimit));
        }
        left = after;
        if left.is_some() {
            found.extend(shared.iter().filter(|name| {
                let name = name.pattern.as_str();
                !before.contains(name) && !wide.iter().any(|old| covers(old, name))
            }));
        }
        // No import has an empty name. That row only says that the names above do not hold here.
        let nothing = ImportAlias {
            folder: folder.to_owned(),
            pattern: String::new(),
            targets: Vec::new(),
        };
        if found.is_empty() && !folder.as_os_str().is_empty() {
            found.push(&nothing);
        }
        into.aliases
            .extend(found.into_iter().map(|alias| ImportAlias {
                folder: folder.to_owned(),
                ..alias.clone()
            }));
    }
}

/// The aliases of each folder with a `tsconfig.json`. One without aliases still ends what holds
/// above it.
fn configs(formats: &Formats) -> HashMap<&Path, Vec<&ImportAlias>> {
    let mut found: HashMap<&Path, Vec<&ImportAlias>> = HashMap::new();
    let files = formats.settings.iter().map(|file| &file.path);
    for path in files.filter(|path| is_script_config(path)) {
        let folder = path.parent().unwrap_or(Path::new(""));
        found.entry(folder).or_default();
    }
    for alias in &formats.aliases {
        found.entry(&alias.folder).or_default().push(alias);
    }
    found
}

/// The names that packages have for others. With two packages of one name it is not clear which
/// one is meant, so both are left out.
fn shared(packages: &[&Manifest], files: &Files<'_>, foreign: &HashSet<&str>) -> Vec<ImportAlias> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in packages.iter().filter_map(|own| own.name.as_deref()) {
        *counts.entry(name).or_default() += 1;
    }
    let is_one = |name: &str| counts.get(name) == Some(&1) && !foreign.contains(name);
    let one = packages.iter();
    let one = one.filter(|own| own.name.as_deref().is_some_and(is_one));
    one.flat_map(|own| path_names(own, files, '.')).collect()
}

/// True when `pattern` also fits the names that `other` fits.
fn covers(pattern: &str, other: &str) -> bool {
    counted::add(1);
    match pattern.split_once('*') {
        Some((start, end)) => {
            other.len() >= pattern.len() - 1 && other.starts_with(start) && other.ends_with(end)
        }
        None => pattern == other,
    }
}

/// The path without its endings: `src/a` for `src/a.d.ts`.
fn stem(path: &str) -> &str {
    let name = path.rfind('/').map_or(0, |slash| slash + 1);
    let end = path[name..].find('.');
    &path[..end.map_or(path.len(), |end| name + end)]
}

/// The names of a package that start with `sign`: `#client` for itself, and `./client` for others,
/// which is `@shop/core/client`. Only files that are there count: most packages name what a build
/// makes later.
fn path_names(package: &Manifest, files: &Files<'_>, sign: char) -> Vec<ImportAlias> {
    let all = package.path_names.iter();
    let all: Vec<&PathName> = all.filter(|own| own.name.starts_with(sign)).collect();
    let wide = all.iter().filter(|own| own.name.contains('*'));
    let wide: Vec<&&PathName> = wide.collect();
    let found = all.iter().filter_map(|own| {
        counted::add(1);
        let targets = own.targets.iter().filter(|target| target.starts_with("./"));
        let targets = targets.filter_map(|target| below(package.folder(), target));
        let targets = targets.filter(|target| match target.split_once('*') {
            Some((start, _)) => {
                let folder = start.rsplit_once('/').map_or("", |(folder, _)| folder);
                files.below(Path::new(folder)).next().is_some()
            }
            None => files.has(Path::new(target)),
        });
        let mut targets: Vec<String> = targets.collect();
        // Which condition holds is not known, and two different files are a doubt. The types beside
        // the code are no other file.
        let is_there = !targets.is_empty();
        if targets.iter().any(|path| stem(path) != stem(&targets[0])) {
            targets.clear();
        }
        let pattern = if sign == '#' {
            own.name.clone()
        } else {
            let name = package.name.as_deref()?;
            format!("{name}{}", own.name.strip_prefix('.')?)
        };
        // A name with `null` or without its file leads nowhere, also when a wider one fits it.
        let is_wider = |other: &&&PathName| {
            counted::add(1);
            other.name != own.name && covers(&other.name, &own.name)
        };
        let is_kept = is_there || wide.iter().any(is_wider);
        (is_kept && pattern.matches('*').count() < 2).then(|| ImportAlias {
            folder: package.folder().to_owned(),
            pattern,
            targets,
        })
    });
    found.collect()
}
