//! Reads lock files.
//!
//! `poetry.lock` and `yarn.lock` have no reader yet.

mod cargo;
mod go_sum;
mod keys;
mod npm;
mod pnpm;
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
        Some("uv.lock") => uv::read(&toml(file.text)?)?,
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
