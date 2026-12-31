//! Reads `pyproject.toml`
//! (<https://packaging.python.org/en/latest/specifications/pyproject-toml/>).

use std::path::Path;

use super::super::settings::{Node, Value};
use super::super::{DependencyKind, Manifest};
use super::need;
use crate::engine::answer::Reason;

pub(super) fn read(root: &Node<'_>, mut into: Manifest) -> Result<Manifest, Reason> {
    let project = |key| root.text_at(&["project", key]);
    let poetry = |key| root.text_at(&["tool", "poetry", key]);
    let of = |key| project(key).or_else(|| poetry(key)).map(str::to_owned);
    into.name = of("name");
    into.version = of("version");
    let table = root.text_at(&["project", "license", "text"]);
    into.licence = of("license").or_else(|| table.map(str::to_owned));

    let (normal, optional) = (DependencyKind::Normal, DependencyKind::Optional);
    let (tests, build) = (DependencyKind::Development, DependencyKind::Build);
    add_list(
        root.items_at(&["build-system", "requires"]),
        build,
        &mut into,
    )?;
    let own = root.items_at(&["project", "dependencies"]);
    add_list(own, normal, &mut into)?;
    for (_, extra) in root.fields_at(&["project", "optional-dependencies"]) {
        add_list(extra.items_at(&[]), optional, &mut into)?;
    }
    for (_, group) in root.fields_at(&["dependency-groups"]) {
        add_list(group.items_at(&[]), tests, &mut into)?;
    }
    let old = root.items_at(&["tool", "uv", "dev-dependencies"]);
    add_list(old, tests, &mut into)?;

    let tables = [("dependencies", normal), ("dev-dependencies", tests)];
    for (key, kind) in tables {
        add_poetry(root.fields_at(&["tool", "poetry", key]), kind, &mut into);
    }
    for (_, group) in root.fields_at(&["tool", "poetry", "group"]) {
        add_poetry(group.fields_at(&["dependencies"]), tests, &mut into);
    }
    for path in [["project", "scripts"], ["project", "gui-scripts"]] {
        handlers(root.fields_at(&path), &mut into);
    }
    for (_, group) in root.fields_at(&["project", "entry-points"]) {
        handlers(group.fields_at(&[]), &mut into);
    }
    handlers(root.fields_at(&["tool", "poetry", "scripts"]), &mut into);
    into.source_folders = source_folders(root);
    Ok(into)
}

/// True when a program says at build time what the package needs.
pub(super) fn is_open(root: &Node<'_>) -> bool {
    let mut open = root.items_at(&["project", "dynamic"]).iter();
    open.any(|name| matches!(name.text(), Some("dependencies" | "optional-dependencies")))
}

/// True when a package stands in a folder with another name, such as `"shop" = "code/shop_impl"`.
pub(super) fn has_other_folder(root: &Node<'_>) -> bool {
    let mut folders = root
        .fields_at(&["tool", "setuptools", "package-dir"])
        .iter();
    folders.any(|(name, node)| {
        let path = node.text().map(Path::new);
        !name.is_empty() && path.is_none_or(|path| !path.ends_with(name.replace('.', "/")))
    })
}

/// Adds texts such as `requests[socks]>=2.8; python_version < "3.9"`
/// (<https://packaging.python.org/en/latest/specifications/dependency-specifiers/>).
fn add_list(items: &[Node<'_>], kind: DependencyKind, into: &mut Manifest) -> Result<(), Reason> {
    for item in items {
        let text = match &item.value {
            Value::Text(text) => text.trim(),
            // `{include-group = "test"}`: that group has its own rows.
            Value::Table(_) => continue,
            Value::Plain(_) | Value::List(_) => return Err(Reason::UnknownForm),
        };
        let (name, wanted) = split(text).ok_or(Reason::UnknownForm)?;
        into.dependencies.push(need(name, wanted, kind, item.line));
    }
    Ok(())
}

/// The name and the versions of a dependency. `None` for a text that is none.
pub(super) fn split(text: &str) -> Option<(&str, &str)> {
    let is_name = |sign: char| sign.is_ascii_alphanumeric() || "-_.".contains(sign);
    let end = text.find(|sign| !is_name(sign)).unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let rest = rest.trim_start();
    let extras = rest.strip_prefix('[').and_then(|own| own.split_once(']'));
    let rest = extras.map_or(rest, |(_, rest)| rest).trim_start();
    let is_whole = rest.is_empty() || rest.starts_with(['=', '<', '>', '!', '~', '(', '@', ';']);
    // An address can hold a `;`, and then a space stands before the mark.
    let mark = if rest.contains('@') { " ;" } else { ";" };
    let wanted = rest.split_once(mark).map_or(rest, |(wanted, _)| wanted);
    (is_whole && !name.is_empty()).then_some((name, wanted))
}

/// Adds `requests = "^2.8"` and `requests = { version = "^2.8", optional = true }`.
fn add_poetry(
    fields: &[(std::borrow::Cow<'_, str>, Node<'_>)],
    kind: DependencyKind,
    into: &mut Manifest,
) {
    for (name, node) in fields.iter().filter(|(name, _)| name != "python") {
        let of = |key| node.text_at(&[key]);
        let texts = [node.text(), of("version"), of("git"), of("path"), of("url")];
        let wanted = texts.into_iter().flatten().next().unwrap_or("*");
        let is_optional = node.flag_at(&["optional"]) == Some(true);
        let kind = if is_optional {
            DependencyKind::Optional
        } else {
            kind
        };
        into.dependencies.push(need(name, wanted, kind, node.line));
    }
}

/// The folders that a build tool or pytest puts into the search path.
fn source_folders(root: &Node<'_>) -> Vec<String> {
    let tool = |path: &[&str]| root.at(&[&["tool"], path].concat());
    let one_of = |path: &[&str]| tool(path).and_then(Node::text).map(str::to_owned);
    let all_of = |path: &[&str]| {
        let own = tool(path);
        let items = own.map_or(&[][..], |own| own.items_at(&[]));
        let texts = own.into_iter().chain(items).filter_map(Node::text);
        texts.map(str::to_owned).collect::<Vec<_>>()
    };
    let mut found = all_of(&["setuptools", "packages", "find", "where"]);
    let folders = root.fields_at(&["tool", "setuptools", "package-dir"]);
    found.extend(folders.iter().filter_map(|(name, node)| {
        let path = node.text()?;
        let above = || {
            path.strip_suffix(&name.replace('.', "/"))?
                .strip_suffix('/')
        };
        // The package `shop` in `code/shop` is found from `code`.
        let folder = if name.is_empty() { Some(path) } else { above() };
        folder.map(str::to_owned)
    }));
    found.extend(one_of(&["pdm", "build", "package-dir"]));
    found.extend(one_of(&["maturin", "python-source"]));
    found.extend(one_of(&["uv", "build-backend", "module-root"]));
    let hatch = ["hatch", "build", "targets", "wheel", "packages"];
    // `src/shop` is the package itself, and Python looks in the folder around it.
    let above = |path: String| path.rsplit_once('/').map(|(above, _)| above.to_owned());
    found.extend(all_of(&hatch).into_iter().filter_map(above));
    let poetry = tool(&["poetry", "packages"]);
    let poetry = poetry.map_or(&[][..], |own| own.items_at(&[]));
    found.extend(
        poetry
            .iter()
            .filter_map(|own| own.text_at(&["from"]).map(str::to_owned)),
    );
    found.extend(all_of(&["pytest", "ini_options", "pythonpath"]));
    found
}

/// Keep only identifiers from a reference such as `package.module:app.start`.
fn handlers(entries: &[(std::borrow::Cow<'_, str>, Node<'_>)], into: &mut Manifest) {
    for (_, entry) in entries {
        let Some((_, target)) = entry.text().and_then(|text| text.split_once(':')) else {
            continue;
        };
        let target = target.split('[').next().unwrap_or_default().trim();
        for name in target.split('.') {
            if !name.is_empty() && name.chars().all(|c| c == '_' || c.is_alphanumeric()) {
                into.handlers.push(name.to_owned());
            }
        }
    }
}
