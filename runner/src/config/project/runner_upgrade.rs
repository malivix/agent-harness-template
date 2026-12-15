//! First upgrade from a runner that cannot parse a project with `[next_ci]`.
//! Only the protected policy at the merge base can supply the replacement pins.

use super::{NextCi, Project};
use crate::exit::HarnessError;
use crate::{git, policy};
use std::path::{Path, PathBuf};

const KEY: &str = "runner_upgrade";
pub(super) const SECTION: &str = "core.runner_upgrade";

fn invalid(path: &Path, help: &str) -> HarnessError {
    HarnessError::Config {
        path: path.to_owned(),
        line: None,
        message: format!("invalid [{SECTION}] proposal\nhelp: {help}"),
    }
}

fn archive_digest(pin: &str) -> Option<&str> {
    pin.split_once(':').map(|(_, hash)| hash)
}

fn allowed(key: &str) -> bool {
    matches!(
        key,
        "runner_rev" | "runner_fingerprint" | "runner_archive" | "rust_on_runner_miss"
    )
}

/// Require a complete binary replacement. Reuse the project proposal's format checks.
fn validate(value: &toml::Value, base: &Project, path: &Path) -> Result<toml::Table, HarnessError> {
    let mut pins = value
        .as_table()
        .cloned()
        .ok_or_else(|| invalid(path, "use a table"))?;
    let from = base.harness.runner_rev.as_str();
    if !git::is_object_id(from)
        || pins.remove("from").as_ref().and_then(toml::Value::as_str) != Some(from)
    {
        return Err(invalid(path, "set from to the active full runner revision"));
    }
    if base.next_ci.is_some() || pins.keys().any(|key| !allowed(key)) {
        return Err(invalid(
            path,
            "stage only one binary change and keep the installer settings",
        ));
    }
    let next: NextCi = toml::Value::Table(pins.clone())
        .try_into()
        .map_err(|error| invalid(path, &format!("check the runner pins ({error})")))?;
    next.validate(base, path, SECTION)?;
    let pin = |name: &str| {
        pins.get(name)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
    };
    if pin("runner_rev") == from
        || pin("runner_fingerprint").is_empty()
        || pin("runner_archive").is_empty()
        || archive_digest(pin("runner_archive")) == archive_digest(&base.ci.runner_archive)
    {
        return Err(invalid(
            path,
            "supply a new revision, fingerprint and archive",
        ));
    }
    Ok(pins)
}

fn pending(policy: &policy::Policy) -> Option<&toml::Value> {
    policy.core.as_ref()?.get(KEY)
}

/// Check the branch's proposed values without applying them.
pub(crate) fn check_staged(project: &Project, policy: &policy::Policy) -> Result<(), HarnessError> {
    if let Some(value) = pending(policy) {
        validate(value, project, Path::new(policy::FILE))?;
    }
    Ok(())
}

pub(super) fn proposal(
    root: &Path,
    revision: &str,
    project: &str,
) -> Result<Option<toml::Table>, HarnessError> {
    let Some(text) = git::show(root, revision, policy::FILE)? else {
        return Ok(None);
    };
    let path = PathBuf::from(format!("{revision}:{}", policy::FILE));
    let raw: toml::Table = crate::config::parse_toml(&text, &path)?;
    let Some(value) = raw.get("core").and_then(|table| table.get(KEY)) else {
        return Ok(None);
    };
    let base = Project::parse(
        project,
        &PathBuf::from(format!("{revision}:{}", super::FILE)),
    )?;
    let pins = validate(value, &base, &path)?;
    if pending(&policy::Policy::load(root)?).is_some() {
        return Err(invalid(
            &path,
            "remove [core.runner_upgrade] while applying its exact pins",
        ));
    }
    Ok(Some(pins))
}
