//! Reads lock files.
//!
//! `poetry.lock` and `yarn.lock` have no reader yet.

mod cargo;
mod digests;
pub(crate) use digests::{archive_digests, empty_prior_lock};
mod go_sum;
mod keys;
mod npm;
mod pnpm;
pub(crate) use pnpm::check_install_names;
mod uv;

use std::sync::Arc;

use super::settings::{json, toml};
use super::{FormatFile, Formats, LockFile, LockedPackage, yaml};
use crate::counted;
use crate::engine::Work;
use crate::engine::answer::Reason;

/// The source of a package that comes from the registry of the user's settings, which the lock
/// file does not name.
const REGISTRY: &str = "registry";

/// Adds the rows of `file` to `Formats::locks`, or nothing with the reason. It never guesses: a form
/// that it does not know is [`Reason::UnknownForm`].
pub(super) fn read(file: &FormatFile<'_>, work: &Work, into: &mut Formats) -> Result<(), Reason> {
    let name = file.path.file_name().and_then(|name| name.to_str());
    let packages = match name {
        Some("Cargo.lock") => cargo::read(&toml(file.text)?)?,
        Some("go.sum") => go_sum::read(file.text)?,
        Some("package-lock.json") => npm::read(&json(file.text)?, work)?,
        Some("pnpm-lock.yaml") => {
            let mut own = Formats::default();
            yaml::read(file, work, &mut own)?;
            pnpm::read(own.yaml.first().ok_or(Reason::UnknownForm)?)?
        }
        Some("uv.lock") => uv::read::<true>(&toml(file.text)?)?,
        _ => return Err(Reason::NotBuilt),
    };
    into.locks.push(LockFile {
        path: Arc::clone(file.path),
        packages,
    });
    Ok(())
}

/// Sorts the needs of a package and drops those that stand there twice, for two groups or systems.
fn once(mut needs: Vec<u32>) -> Vec<u32> {
    counted::add(needs.len() as u64);
    needs.sort_unstable();
    needs.dedup();
    needs
}

/// The position of the next package.
fn next(packages: &[LockedPackage]) -> Result<u32, Reason> {
    u32::try_from(packages.len()).map_err(|_error| Reason::TooLarge)
}

#[cfg(test)]
mod tests;

/// Read a second graph without development groups, only for inventory comparisons.
/// Keep the original readers' version, alias and workspace resolution.
pub(crate) fn production_graph(
    file: &FormatFile<'_>,
    work: &Work,
) -> Result<Vec<LockedPackage>, Reason> {
    match file.path.file_name().and_then(|s| s.to_str()) {
        Some("uv.lock") => {
            let root = toml(file.text)?;
            package_list(&root)?;
            uv::read::<false>(&root)
        }
        Some("pnpm-lock.yaml") => {
            let mut own = Formats::default();
            yaml::read(file, work, &mut own)?;
            pnpm::packages::<false>(own.yaml.first().ok_or(Reason::UnknownForm)?)
        }
        _ => Err(Reason::UnknownForm),
    }
}

/// The npm reader above skips symbolic links. Use the same positions for development-only entries.
pub(crate) fn npm_development(text: &str) -> Result<std::collections::HashSet<usize>, Reason> {
    use super::settings::Value;
    let root = json(text)?;
    if !matches!(root.at(&["lockfileVersion"]).map(|n|&n.value),Some(Value::Plain(v)) if matches!(v.as_ref(),"2"|"3"))
        || !matches!(
            root.at(&["packages"]).map(|n| &n.value),
            Some(Value::Table(_))
        )
    {
        return Err(Reason::UnknownForm);
    }
    let rows = root.at(&["packages"]).ok_or(Reason::UnknownForm)?.fields();
    let packages = rows
        .iter()
        .filter(|(_, node)| node.flag_at(&["link"]) != Some(true));
    Ok(packages
        .enumerate()
        .filter_map(|(i, (_, node))| (node.flag_at(&["dev"]) == Some(true)).then_some(i))
        .collect())
}

fn package_list(root: &super::settings::Node<'_>) -> Result<(), Reason> {
    use super::settings::Value;
    match root.at(&["package"]).map(|node| &node.value) {
        Some(Value::List(_)) => Ok(()),
        _ => Err(Reason::UnknownForm),
    }
}

/// A missing version denotes the older Cargo format with no version field.
pub(crate) fn inventory_cargo(text: &str) -> Result<(), Reason> {
    use super::settings::Value;
    let root = toml(text)?;
    if let Some(node) = root.at(&["version"])
        && !matches!(&node.value, Value::Plain(v) if matches!(v.as_ref(),"2"|"3"|"4"))
    {
        return Err(Reason::UnknownForm);
    }
    package_list(&root)?;
    for item in root.items_at(&["package"]) {
        // Only a missing source identifies a local crate.
        if item.at(&["source"]).is_some() && item.text_at(&["source"]).is_none() {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(())
}
