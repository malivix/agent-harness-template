//! Packages of Python: where their modules stand.

use std::path::{Path, PathBuf};

use super::super::Manifest;
use super::super::manifest::{has_own_folder, is_requirements};
use super::{Files, below};
use crate::engine::SourcePackage;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::SourceLanguage;

/// The name that most packages have in an import. `PyYAML` is `yaml` there, and no manifest says
/// so.
pub(super) fn import_name(name: &str) -> String {
    name.replace('-', "_").to_lowercase()
}

/// True when the gap hides only what a package needs, and nothing about its modules.
pub(super) fn hides_only_needs(gap: &Gap) -> bool {
    let name = gap.path.file_name().and_then(|name| name.to_str());
    match name {
        Some("Pipfile" | "environment.yml" | "environment.yaml") => true,
        Some("setup.cfg" | "setup.py") => gap.reason == Reason::PartUnread,
        _ => gap.reason == Reason::PartUnread && is_requirements(&gap.path),
    }
}

/// Adds a package. All manifests of a folder are for one package, and so are the lists for pip in a
/// folder of their own.
pub(super) fn add(manifest: &Manifest, packages: &mut Vec<SourcePackage>) {
    let mut package = super::package(manifest, SourceLanguage::Python, import_name);
    package_folder(manifest).clone_into(&mut package.folder);
    let mut others = packages.iter_mut();
    let other =
        others.find(|own| own.language == SourceLanguage::Python && own.folder == package.folder);
    match other {
        Some(own) => {
            own.dependencies.append(&mut package.dependencies);
            if own.name.is_empty() {
                own.name = package.name;
            }
        }
        None => packages.push(package),
    }
}

fn package_folder(manifest: &Manifest) -> &Path {
    let folder = manifest.folder();
    let around = folder.parent().filter(|_| has_own_folder(&manifest.path));
    around.unwrap_or(folder)
}

/// The folders of a manifest, below the root. When it names none, `src` counts: all build tools
/// look there by themselves, when it is not a package itself.
pub(super) fn source_folders(manifest: &Manifest, files: &Files<'_>) -> Vec<PathBuf> {
    let folder = package_folder(manifest);
    if manifest.source_folders.is_empty() {
        let usual = folder.join("src");
        let is_package = files.has(&usual.join("__init__.py"));
        let has_files = files.below(&usual).next().is_some();
        return if has_files && !is_package {
            vec![usual]
        } else {
            Vec::new()
        };
    }
    let written = manifest.source_folders.iter();
    let written = written.filter_map(|path| below(folder, path));
    written.map(|path| Path::new(&path).to_owned()).collect()
}
