//! First upgrade from a runner that cannot parse a project with `[next_ci]`.
//! Only the protected policy at the merge base can supply the replacement pins.

use super::{NextCi, Project, is_archive_pin, is_digest};
use crate::exit::HarnessError;
use crate::{git, policy};
use std::path::{Path, PathBuf};

const KEY: &str = "runner_upgrade";
pub(super) const SECTION: &str = "core.runner_upgrade";

fn archive_digest(pin: &str) -> Option<&str> {
    pin.split_once(':').map(|(_, hash)| hash)
}

pub(super) fn proposal(
    root: &Path,
    rev: &str,
    project: &str,
) -> Result<Option<toml::Table>, HarnessError> {
    let Some(text) = git::show(root, rev, policy::FILE)? else {
        return Ok(None);
    };
    let path = PathBuf::from(format!("{rev}:{}", policy::FILE));
    let raw: toml::Table = crate::config::parse_toml(&text, &path)?;
    let Some(value) = raw.get("core").and_then(|table| table.get(KEY)) else {
        return Ok(None);
    };
    let invalid = |help: &str| HarnessError::Config {
        path: path.clone(),
        line: None,
        message: format!("invalid [core.runner_upgrade] proposal\nhelp: {help}"),
    };
    let base = Project::parse(project, &PathBuf::from(format!("{rev}:{}", super::FILE)))?;
    let mut pins = value
        .as_table()
        .cloned()
        .ok_or_else(|| invalid("use a table"))?;
    let from = base.harness.runner_rev.as_str();
    if !git::is_object_id(from)
        || pins.remove("from").as_ref().and_then(toml::Value::as_str) != Some(from)
    {
        return Err(invalid("set from to the active full runner revision"));
    }
    if base.next_ci.is_some()
        || pins.keys().any(|key| {
            !matches!(
                key.as_str(),
                "runner_rev" | "runner_fingerprint" | "runner_archive" | "rust_on_runner_miss"
            )
        })
    {
        return Err(invalid(
            "stage only one binary change and keep the installer settings",
        ));
    }
    let pin = |name: &str| {
        pins.get(name)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
    };
    let archive = pin("runner_archive");
    if pin("runner_rev") == from
        || !is_digest(pin("runner_fingerprint"))
        || !is_archive_pin(archive)
        || archive_digest(archive) == archive_digest(&base.ci.runner_archive)
    {
        return Err(invalid("supply a new revision, fingerprint and archive"));
    }
    let next: NextCi = toml::Value::Table(pins.clone())
        .try_into()
        .map_err(|error| invalid(&format!("check the runner pins ({error})")))?;
    next.validate(&base, &path, SECTION)?;
    if policy::Policy::load(root)?
        .core
        .is_some_and(|core| core.contains_key(KEY))
    {
        return Err(invalid(
            "remove [core.runner_upgrade] while applying its exact pins",
        ));
    }
    Ok(Some(pins))
}
