//! The workspace members as the checks read them: name, folder, manifest and the `.rs` files
//! each member owns.

use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;

use crate::exit::HarnessError;
use crate::verify::crates::CARGO_FAILED;
mod member;
pub use member::Member;

fn metadata_error(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "run cargo metadata --no-deps --locked in the checkout to see the fault"
            .to_owned(),
    }
}

/// The workspace members under `root`, sorted by name. A root with no `Cargo.toml` has the
/// members of each outermost workspace one or two folders down.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `cargo metadata` fails or a member sits outside
/// the root.
pub fn members(root: &Path) -> Result<Vec<Member>, HarnessError> {
    let is_cargo = |folder: &Path| folder.join("Cargo.toml").is_file();
    if is_cargo(root) {
        return members_at(root, root);
    }
    let mut folders = crate::scaffold::detect::candidates(root);
    folders.retain(|folder| is_cargo(folder));
    if folders.is_empty() {
        return members_at(root, root);
    }
    let mut found = Vec::new();
    let mut outer: Option<&PathBuf> = None;
    for folder in &folders {
        if outer.is_some_and(|outer| folder.starts_with(outer)) {
            continue;
        }
        outer = Some(folder);
        found.extend(members_at(root, folder)?);
    }
    found.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(found)
}

/// The members of the workspace at `folder`, with paths relative to `root`.
fn members_at(root: &Path, folder: &Path) -> Result<Vec<Member>, HarnessError> {
    let metadata = MetadataCommand::new()
        .manifest_path(folder.join("Cargo.toml"))
        .current_dir(folder)
        .no_deps()
        .other_options(vec!["--locked".to_owned()])
        .exec()
        .map_err(|error| metadata_error(format!("{CARGO_FAILED}: {error}")))?;
    let canonical = crate::real_path::canonical(root);
    let mut found = Vec::new();
    for package in metadata.workspace_packages() {
        let manifest = package.manifest_path.as_std_path();
        let relative = manifest
            .strip_prefix(&canonical)
            .or_else(|_| manifest.strip_prefix(root))
            .map_err(|error| {
                metadata_error(format!(
                    "member {} sits outside {}: {error}",
                    package.name,
                    root.display()
                ))
            })?;
        let relative_to_root = |path: &Path| {
            path.strip_prefix(&canonical)
                .or_else(|_| path.strip_prefix(root))
                .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
        };
        let mut targets: Vec<PathBuf> = package
            .targets
            .iter()
            .map(|target| relative_to_root(target.src_path.as_std_path()))
            .collect();
        targets.sort();
        targets.dedup();
        found.push(Member {
            name: package.name.to_string(),
            dir: relative.parent().map_or_default(Path::to_path_buf),
            manifest: relative.to_path_buf(),
            targets,
        });
    }
    found.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(found)
}
