//! Crates: where they start, and what they call each other.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::super::manifest::TargetKind;
use super::super::{DependencyKind as Needed, Manifest, ManifestKind};
use super::{Files, below};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::SourceLanguage;
use crate::engine::{Dependency, DependencyKind, EntryKind, PackageEntry, SourcePackage};

/// The name of the library of each crate in the project, by the name of the crate. `None` when
/// several crates have the name.
pub(super) type Libraries<'a> = HashMap<&'a str, Option<String>>;

pub(super) fn libraries(manifests: &[Manifest]) -> Libraries<'_> {
    let mut found = Libraries::new();
    let crates = manifests
        .iter()
        .filter(|own| own.kind == ManifestKind::Cargo);
    for manifest in crates {
        if let Some(name) = manifest.name.as_deref() {
            let entry = found.entry(name);
            entry
                .and_modify(|kept| *kept = None)
                .or_insert_with(|| Some(library_name(manifest)));
        }
    }
    found
}

fn library_name(manifest: &Manifest) -> String {
    let mut entries = manifest.entries.iter();
    let library = entries.find(|entry| entry.kind == TargetKind::Library);
    let own = library.and_then(|entry| entry.name.as_deref());
    plain(own.or(manifest.name.as_deref()).unwrap_or_default())
}

fn plain(name: &str) -> String {
    name.replace('-', "_")
}

pub(super) fn package(
    manifest: &Manifest,
    files: &Files<'_>,
    libraries: &Libraries<'_>,
    gaps: &mut Vec<Gap>,
) -> SourcePackage {
    let needs = manifest.imported().map(|(name, need)| {
        let known = libraries.get(need.name.as_str());
        let library = known.cloned().flatten();
        let package = library.unwrap_or_else(|| plain(&need.name));
        // From a registry comes another version than the crate here, so the name must not lead to it.
        let is_other = known.is_some() && !need.is_local;
        Dependency {
            // A name that the manifest gives comes before the one of the library.
            name: if name == need.name {
                package.clone()
            } else {
                plain(name)
            },
            package: (!is_other).then_some(package),
            kind: if need.kind == Needed::Build {
                DependencyKind::Build
            } else {
                DependencyKind::Normal
            },
        }
    });
    SourcePackage {
        language: SourceLanguage::Rust,
        name: library_name(manifest),
        folder: manifest.folder().to_owned(),
        entries: entries(manifest, files, gaps),
        dependencies: needs.collect(),
    }
}

/// All targets, as Cargo finds them: those of the manifest, and then those by place that no name
/// and no path of the manifest means already
/// (<https://doc.rust-lang.org/cargo/reference/cargo-targets.html#target-auto-discovery>).
fn entries(manifest: &Manifest, files: &Files<'_>, gaps: &mut Vec<Gap>) -> Vec<PackageEntry> {
    let mut found = Vec::new();
    for kind in [
        TargetKind::Library,
        TargetKind::Program,
        TargetKind::Example,
        TargetKind::Test,
        TargetKind::Benchmark,
        TargetKind::Build,
    ] {
        let written = manifest.entries.iter().filter(|entry| entry.kind == kind);
        let written: Vec<_> = written.collect();
        let is_searched = manifest.searched.contains(&kind);
        if written.is_empty() && !is_searched {
            continue;
        }
        let mut places = by_place(manifest, kind, files);
        for entry in written {
            let name = entry.name.as_deref();
            let by_name = places
                .iter()
                .position(|(own, _)| Some(own.as_str()) == name);
            let path = match &entry.path {
                Some(path) => below(manifest.folder(), path).map(PathBuf::from),
                None if kind == TargetKind::Library => places.first().map(|(_, path)| path.clone()),
                None => by_name.map(|at| places[at].1.clone()),
            };
            places
                .retain(|(own, place)| Some(own.as_str()) != name && Some(place) != path.as_ref());
            match path {
                Some(path) => found.push((kind, path)),
                None => gaps.push(Gap::file(&manifest.path, Reason::UnknownForm)),
            }
        }
        if is_searched {
            found.extend(places.into_iter().map(|(_, path)| (kind, path)));
        }
    }
    let found = found.into_iter().map(|(kind, path)| PackageEntry {
        path,
        kind: match kind {
            TargetKind::Library => EntryKind::Library,
            TargetKind::Build => EntryKind::Build,
            TargetKind::Program
            | TargetKind::Example
            | TargetKind::Test
            | TargetKind::Benchmark => EntryKind::Program,
        },
    });
    found.collect()
}

/// The targets at the usual places, with their names.
fn by_place(manifest: &Manifest, kind: TargetKind, files: &Files<'_>) -> Vec<(String, PathBuf)> {
    let own = manifest.folder();
    let one = |path: &str| {
        let path = own.join(path);
        let name = manifest.name.clone().unwrap_or_default();
        files.has(&path).then_some((name, path))
    };
    let (single, folder) = match kind {
        TargetKind::Library => return one("src/lib.rs").into_iter().collect(),
        TargetKind::Build => return one("build.rs").into_iter().collect(),
        TargetKind::Program => (one("src/main.rs"), "src/bin"),
        TargetKind::Example => (None, "examples"),
        TargetKind::Test => (None, "tests"),
        TargetKind::Benchmark => (None, "benches"),
    };
    let folder = own.join(folder);
    let inner = files.below(&folder).filter_map(|path| {
        let mut parts = path.strip_prefix(&folder).ok()?.iter();
        let first = Path::new(parts.next()?);
        let is_target = match (parts.next(), parts.next()) {
            (None, _) => first.extension().is_some_and(|ending| ending == "rs"),
            (Some(name), None) => name == "main.rs",
            _ => false,
        };
        let name = if path.parent() == Some(&folder) {
            first.file_stem()
        } else {
            first.file_name()
        };
        let name = name?.to_str().filter(|name| !name.starts_with('.'))?;
        is_target.then(|| (name.to_owned(), path.to_owned()))
    });
    single.into_iter().chain(inner).collect()
}
