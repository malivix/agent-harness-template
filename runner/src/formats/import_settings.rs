//! What imports need to know from the manifests of a side.

mod cargo;
mod python;
mod script;

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use super::{FormatKind, Formats, Manifest, ManifestKind};
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::{SideSet, SourceLanguage, SourceSet};
use crate::engine::{Dependency, DependencyKind, ProjectSettings, SourcePackage};

/// Puts the manifests and aliases of one side in the form that imports need. `set` says which of
/// the files that a manifest names exist on `side`. A manifest among `Formats::gaps` is a gap here too.
#[must_use]
pub fn project_settings(formats: &Formats, set: &SourceSet, side: SideSet) -> ProjectSettings {
    let is_ours = |gap: &&Gap| {
        let path = &gap.path;
        let is_manifest = FormatKind::of(path) == Some(FormatKind::Manifest);
        // Without a folder of its own choice such a file only hides what the package needs, and
        // that decides nothing here: a name that no file of the project has is one from outside.
        let is_usual = gap.reason == Reason::PartUnread && python::is_needs_alone(path);
        path.as_os_str().is_empty() || (is_manifest && !is_usual) || is_script_config(path)
    };
    let gaps = set.gaps.iter().chain(&formats.gaps);
    let mut settings = ProjectSettings {
        packages: Vec::with_capacity(formats.manifests.len()),
        aliases: Vec::new(),
        source_folders: Vec::new(),
        gaps: gaps.filter(is_ours).cloned().collect(),
    };
    let files = set.files.iter().filter(|file| file.side.has(side));
    let mut files: Vec<&Arc<Path>> = files.map(|file| &file.path).collect();
    files.sort_unstable();
    files.dedup();
    let files = Files { sorted: files };
    let libraries = cargo::libraries(&formats.manifests);
    let foreign = script::foreign(&formats.manifests);
    for manifest in &formats.manifests {
        let package = match manifest.kind {
            ManifestKind::Cargo if manifest.name.is_none() => continue,
            ManifestKind::Cargo => cargo::package(manifest, &files, &libraries, &mut settings.gaps),
            ManifestKind::GoModule => package(manifest, SourceLanguage::Go, str::to_owned),
            ManifestKind::Npm => script::package(manifest, &foreign),
            ManifestKind::Python => {
                let folders = python::source_folders(manifest, &files);
                settings.source_folders.extend(folders);
                python::add(manifest, &mut settings.packages);
                continue;
            }
        };
        settings.packages.push(package);
    }
    settings
        .packages
        .sort_by(|one, two| one.folder.cmp(&two.folder));
    settings.source_folders.sort_unstable();
    settings.source_folders.dedup();
    script::add_aliases(formats, &files, &foreign, &mut settings);
    settings
}

/// A package without entries. `import_name` gives the name in an import from the one in the file.
fn package(
    manifest: &Manifest,
    language: SourceLanguage,
    import_name: impl Fn(&str) -> String,
) -> SourcePackage {
    let direct = manifest.imported().map(|(name, need)| (name, &need.name));
    let indirect = manifest
        .indirect
        .iter()
        .map(|need| (need.name.as_str(), &need.name));
    let needs = direct.chain(indirect).map(|(name, package)| Dependency {
        name: import_name(name),
        package: Some(import_name(package)),
        // Only Cargo keeps what a build script sees apart.
        kind: DependencyKind::Normal,
    });
    SourcePackage {
        language,
        name: import_name(manifest.name.as_deref().unwrap_or_default()),
        folder: manifest.folder().to_owned(),
        entries: Vec::new(),
        dependencies: needs.collect(),
    }
}

/// All paths of the project in order, so the files of a folder stand together.
struct Files<'a> {
    sorted: Vec<&'a Arc<Path>>,
}

impl Files<'_> {
    fn has(&self, path: &Path) -> bool {
        self.sorted
            .binary_search_by(|own| (***own).cmp(path))
            .is_ok()
    }

    /// The files below a folder.
    fn below(&self, folder: &Path) -> impl Iterator<Item = &Path> {
        let start = self.sorted.partition_point(|own| &***own < folder);
        let rest = self.sorted[start..].iter().map(|own| &***own);
        rest.take_while(move |own| own.starts_with(folder))
    }
}

/// True for the files that TypeScript and editors look for by themselves.
pub(super) fn is_script_config(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    matches!(name, Some("tsconfig.json" | "jsconfig.json"))
}

/// The path that `written` means from `folder`, with `/` between its parts. `None` when it leads
/// out of the project.
pub(super) fn below(folder: &Path, written: &str) -> Option<String> {
    let mut path = PathBuf::new();
    for part in folder.join(written).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir => {
                if !path.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let parts: Option<Vec<&str>> = path.iter().map(|part| part.to_str()).collect();
    Some(parts?.join("/"))
}
