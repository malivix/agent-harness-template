//! The workspace members as the checks read them: name, folder, manifest and the `.rs` files
//! each member owns.

use std::path::{Path, PathBuf};

use cargo_metadata::MetadataCommand;

use crate::exit::HarnessError;
mod member;
pub use member::Member;

fn metadata_error(what: String) -> HarnessError {
    HarnessError::Environment {
        what,
        install: "run cargo metadata --no-deps --locked in the checkout to see the fault"
            .to_owned(),
    }
}

/// The workspace members under `root`, sorted by name.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when `cargo metadata` fails or a member sits outside
/// the root.
pub fn members(root: &Path) -> Result<Vec<Member>, HarnessError> {
    let metadata = MetadataCommand::new()
        .manifest_path(root.join("Cargo.toml"))
        .current_dir(root)
        .no_deps()
        .other_options(vec!["--locked".to_owned()])
        .exec()
        .map_err(|error| metadata_error(format!("cargo metadata failed: {error}")))?;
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
