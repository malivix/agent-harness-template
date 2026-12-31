//! Manifest sections the general reader can skip must not establish absence.
use super::Reason;
use serde_json::Value;
use std::path::Path;

fn object(value: &Value) -> Result<&serde_json::Map<String, Value>, Reason> {
    value.as_object().ok_or(Reason::UnknownForm)
}

fn cargo(value: &Value) -> Result<(), Reason> {
    let table = object(value)?;
    let names = [
        "dependencies",
        "dev-dependencies",
        "dev_dependencies",
        "build-dependencies",
        "build_dependencies",
    ];
    for group in names.iter().filter_map(|name| table.get(*name)) {
        for item in object(group)?.values() {
            if item.is_string() {
                continue;
            }
            let fields = object(item)?;
            if ["git", "registry", "registry-index"]
                .iter()
                .any(|key| fields.contains_key(*key))
            {
                return Err(Reason::UnclearLink);
            }
            if ["package", "path", "version"]
                .iter()
                .any(|key| fields.get(*key).is_some_and(|v| !v.is_string()))
            {
                return Err(Reason::UnknownForm);
            }
        }
    }
    Ok(())
}

fn python(value: &Value) -> Result<(), Reason> {
    let list = |list: &Value| {
        if list
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
        {
            Ok(())
        } else {
            Err(Reason::UnknownForm)
        }
    };
    if let Some(project) = value.get("project") {
        object(project)?;
    }
    if let Some(build) = value.get("build-system") {
        object(build)?;
    }
    for path in [
        "/project/dependencies",
        "/build-system/requires",
        "/tool/uv/dev-dependencies",
    ] {
        if let Some(items) = value.pointer(path) {
            list(items)?;
        }
    }
    for path in ["/project/optional-dependencies", "/dependency-groups"] {
        if let Some(items) = value.pointer(path) {
            for group in object(items)?.values() {
                list(group)?;
            }
        }
    }
    if value.pointer("/tool/uv/sources").is_some() || value.pointer("/tool/poetry").is_some() {
        return Err(Reason::UnclearLink);
    }
    Ok(())
}

pub(super) fn validate(path: &Path, text: &str) -> Result<(), Reason> {
    if path.ends_with("package.json") {
        let root: Value = serde_json::from_str(text).map_err(|_bad| Reason::UnknownForm)?;
        for name in [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ] {
            if let Some(group) = root.get(name)
                && object(group)?
                    .values()
                    .any(|v| v.as_str().is_none_or(|value| value.starts_with("npm:")))
            {
                return Err(Reason::UnclearLink);
            }
        }
    } else if path.ends_with("Cargo.toml") || path.ends_with("pyproject.toml") {
        let data: Value = toml::from_str(text).map_err(|_bad| Reason::UnknownForm)?;
        if path.ends_with("Cargo.toml") {
            cargo(&data)?;
            if let Some(workspace) = data.get("workspace") {
                cargo(workspace)?;
            }
            if let Some(targets) = data.get("target") {
                for target in object(targets)?.values() {
                    cargo(target)?;
                }
            }
            if data.get("patch").is_some() || data.get("replace").is_some() {
                return Err(Reason::UnclearLink);
            }
        } else {
            python(&data)?;
        }
    }
    Ok(())
}

// The general lock graph keeps the package name after resolving an alias.
// Require the original installation name and the root's request to agree.
pub(super) fn npm_lock(text: &str, owner: &str) -> Result<(), Reason> {
    let value: Value = serde_json::from_str(text).map_err(|_bad| Reason::UnknownForm)?;
    let bad = Reason::UnclearLink;
    let packages = object(value.get("packages").ok_or(bad)?)?;
    let root = object(packages.get("").ok_or(bad)?)?;
    if root.get("name").and_then(Value::as_str).unwrap_or_default() != owner {
        return Err(bad);
    }
    for field in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        let Some(group) = root.get(field) else {
            continue;
        };
        for (name, version) in object(group)? {
            if version.as_str().is_none_or(|v| v.starts_with("npm:")) {
                return Err(bad);
            }
            if let Some(item) = packages.get(&format!("node_modules/{name}"))
                && (item.get("link").and_then(Value::as_bool) == Some(true)
                    || item
                        .get("name")
                        .is_some_and(|own| own.as_str() != Some(name)))
            {
                return Err(bad);
            }
        }
    }
    Ok(())
}
