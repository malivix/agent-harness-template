//! Reads manifests.

mod cargo;
mod entry;
mod go;
mod npm;
mod path_name;
mod python;
mod requirements;

use super::settings::{self, json, toml};
use super::{Dependency, DependencyKind, FormatFile, Formats, Manifest, ManifestKind, yaml};
use crate::engine::Work;
use crate::engine::answer::{Gap, Reason};
pub(super) use cargo::FROM_WORKSPACE;
pub use entry::{ManifestEntry, TargetKind};
pub use path_name::PathName;
pub(super) use requirements::{has_own_folder, is_list as is_requirements};

/// Adds the rows of `file` to `Formats::manifests`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
///
/// What a member takes from its Cargo workspace stays open here:
/// [`read_side`](super::read_side) fills it from the other file.
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let name = file.path.file_name().and_then(|name| name.to_str());
    let empty = |kind| Manifest::new(file.path, kind);
    let manifest = match name {
        Some("Cargo.toml") => cargo::read(&toml(file.text)?, empty(ManifestKind::Cargo))?,
        Some("go.mod") => go::read(file.text, empty(ManifestKind::GoModule))?,
        Some("package.json") => npm::read(&json(file.text)?, empty(ManifestKind::Npm))?,
        Some("pyproject.toml") => {
            let root = toml(file.text)?;
            if python::is_open(&root) || python::has_other_folder(&root) {
                into.gaps.push(Gap::file(file.path, Reason::PartUnread));
            }
            python::read(&root, empty(ManifestKind::Python))?
        }
        Some("setup.py" | "setup.cfg") => return setup(file, work, into),
        Some("Pipfile") => return Err(Reason::NotBuilt),
        Some("environment.yml" | "environment.yaml") => return environment(file, work, into),
        _ => requirements::read(file, empty(ManifestKind::Python), &mut into.gaps)?,
    };
    into.manifests.push(manifest);
    Ok(())
}

/// Says that nobody reads what a package names in `setup.py` or `setup.cfg`. Its needs are then
/// not known, and with `package_dir` the names of its modules neither.
fn setup(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let is_config = file.path.extension().is_some_and(|ending| ending == "cfg");
    if is_config {
        settings::read(file, work, into)?;
        if !file.text.lines().any(|line| line.trim_end() == "[options]") {
            return Ok(());
        }
    }
    // Any program can have the name `setup.py`.
    if !is_config
        && !["setuptools", "distutils"]
            .iter()
            .any(|tool| file.text.contains(tool))
    {
        return Ok(());
    }
    let has_folders = file.text.contains("package_dir");
    Err(if has_folders {
        Reason::NotBuilt
    } else {
        Reason::PartUnread
    })
}

/// Adds the rows of a YAML file. When it names the needs of conda, nobody reads those yet.
fn environment(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    yaml::read(file, work, into)?;
    let mut nodes = into.yaml.last().into_iter().flat_map(|tree| &tree.nodes);
    let is_conda =
        nodes.any(|node| node.parent == Some(0) && node.key.as_deref() == Some("dependencies"));
    if is_conda {
        return Err(Reason::NotBuilt);
    }
    Ok(())
}

fn need(name: &str, wanted: &str, kind: DependencyKind, line: u32) -> Dependency {
    Dependency {
        name: name.to_owned(),
        wanted: wanted.trim().to_owned(),
        kind,
        is_local: false,
        line,
    }
}

#[cfg(test)]
mod tests;
