//! Reads `pnpm-lock.yaml`, version 9.
//!
//! A row is a package with its version. pnpm keeps one for each choice of its peers under
//! `snapshots`, and here they are one: their needs together. A folder of the project is a row with
//! its path as name, because the file does not say how the package there is called. Such a folder
//! can also stand only in a link.

use std::borrow::Cow;
use std::collections::HashMap;

use super::super::settings::{Node, Value};
use super::super::{LockedPackage, YamlTree};
use super::{REGISTRY, next, once};
use crate::engine::answer::Reason;

pub(super) fn read(tree: &YamlTree) -> Result<Vec<LockedPackage>, Reason> {
    packages::<true>(tree)
}

pub(super) fn packages<const WITH_DEV: bool>(
    tree: &YamlTree,
) -> Result<Vec<LockedPackage>, Reason> {
    let mut packages = Vec::new();
    // A first document can lock pnpm itself.
    for root in documents(tree) {
        if root.at(&["lockfileVersion"]).and_then(Node::text) != Some("9.0") {
            return Err(Reason::UnknownForm);
        }
        if !WITH_DEV {
            for name in ["packages", "importers", "snapshots"] {
                if let Some(group) = root.at(&[name])
                    && !matches!(group.value, Value::Table(_))
                {
                    return Err(Reason::UnknownForm);
                }
            }
        }
        add::<WITH_DEV>(&root, &mut packages)?;
    }
    // A package gets needs from each of its snapshots, so they are sorted only at the end.
    for package in &mut packages {
        package.needs = package.needs.take().map(once);
    }
    Ok(packages)
}

fn add<const WITH_DEV: bool>(
    root: &Node<'_>,
    packages: &mut Vec<LockedPackage>,
) -> Result<(), Reason> {
    let mut places: HashMap<Cow<'_, str>, u32> = HashMap::new();
    let importers = root.fields_at(&["importers"]);
    for (folder, node) in importers {
        places.insert(Cow::Borrowed(folder), next(packages)?);
        packages.push(row(folder, "", node.line));
    }
    for (key, node) in root.fields_at(&["packages"]) {
        let (name, version) = split(key).ok_or(Reason::UnknownForm)?;
        let address = node.text_at(&["resolution", "tarball"]);
        places.insert(Cow::Borrowed(key), next(packages)?);
        packages.push(LockedPackage {
            source: Some(address.unwrap_or(REGISTRY).to_owned()),
            ..row(
                name,
                node.text_at(&["version"]).unwrap_or(version),
                node.line,
            )
        });
    }
    for (folder, node) in importers {
        let lists = node.fields().iter().filter(|(key, _)| {
            key.ends_with("ependencies") && (WITH_DEV || key != "devDependencies")
        });
        let needs = lists.flat_map(|(_, list)| list.fields());
        // `configDependencies` can have the version without more.
        let needs = needs.map(|(name, own)| {
            let version = own.text_at(&["version"]).or_else(|| own.text());
            (name.as_ref(), version, own.line)
        });
        link((folder, folder), needs, &mut places, packages)?;
    }
    for (key, node) in root.fields_at(&["snapshots"]) {
        let lists = [&["dependencies"], &["optionalDependencies"]];
        let needs = lists.into_iter().flat_map(|list| node.fields_at(list));
        let needs = needs.map(|(name, own)| (name.as_ref(), own.text(), own.line));
        link((without_peers(key), "."), needs, &mut places, packages)?;
    }
    Ok(())
}

fn row(name: &str, version: &str, line: u32) -> LockedPackage {
    LockedPackage {
        name: name.to_owned(),
        version: version.to_owned(),
        source: None,
        needs: Some(Vec::new()),
        line,
    }
}

/// Adds the needs of the package at `key`, whose links start at `folder`. A need is a name, a
/// version and its line.
fn link<'n>(
    (key, folder): (&str, &str),
    needs: impl Iterator<Item = (&'n str, Option<&'n str>, u32)>,
    places: &mut HashMap<Cow<'_, str>, u32>,
    packages: &mut Vec<LockedPackage>,
) -> Result<(), Reason> {
    let mut found = Vec::new();
    for (name, version, line) in needs {
        let version = without_peers(version.ok_or(Reason::UnknownForm)?);
        if let Some(path) = version.strip_prefix("link:") {
            let linked = beside(folder, path);
            let place = if let Some(place) = places.get(linked.as_str()) {
                *place
            } else {
                let place = next(packages)?;
                packages.push(row(&linked, "", line));
                places.insert(Cow::Owned(linked), place);
                place
            };
            found.push(place);
            continue;
        }
        // Under another name the version is the whole key of the package.
        let own = places.get(format!("{name}@{version}").as_str());
        let place = own.or_else(|| places.get(version));
        found.push(*place.ok_or(Reason::UnknownForm)?);
    }
    let at = *places.get(key).ok_or(Reason::UnknownForm)?;
    let package = packages.get_mut(at as usize).ok_or(Reason::UnknownForm)?;
    package.needs.get_or_insert_default().append(&mut found);
    Ok(())
}

/// `a@1.0.0(b@2.0.0)` without what stands in brackets.
fn without_peers(key: &str) -> &str {
    key.split_once('(').map_or(key, |(own, _)| own)
}

/// The name and the version of `@scope/name@1.0.0`.
fn split(key: &str) -> Option<(&str, &str)> {
    let scope = usize::from(key.starts_with('@'));
    let end = key[scope..].find('@')? + scope;
    Some((&key[..end], &key[end + 1..]))
}

/// The folder that `path` means from `folder`. The root is `.`, and one outside starts with `..`.
fn beside(folder: &str, path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            name => parts.push(name),
        }
    }
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

/// The documents of a YAML file as nodes. The nodes of the tree stand after the one around them,
/// so from the last to the first each is whole when it is put into that one.
pub(super) fn documents(tree: &YamlTree) -> Vec<Node<'_>> {
    let mut below: Vec<Vec<(Option<&str>, Node<'_>)>> = vec![Vec::new(); tree.nodes.len()];
    let mut roots = Vec::new();
    for (at, own) in tree.nodes.iter().enumerate().rev() {
        let mut inner = std::mem::take(&mut below[at]);
        inner.reverse();
        let is_list = inner.first().is_some_and(|(key, _)| key.is_none());
        let value = match &own.value {
            Some(text) => Value::Text(Cow::Borrowed(text.reveal())),
            None if is_list => Value::List(inner.into_iter().map(|(_, node)| node).collect()),
            None => {
                let fields = inner.into_iter();
                let fields = fields.map(|(key, node)| (Cow::Borrowed(key.unwrap_or("")), node));
                Value::Table(fields.collect())
            }
        };
        let node = Node {
            value,
            line: own.line,
        };
        match own.parent.and_then(|parent| below.get_mut(parent as usize)) {
            Some(around) => around.push((own.key.as_deref(), node)),
            None => roots.push(node),
        }
    }
    roots.reverse();
    roots
}

/// Reject a direct edge whose lock key is an alias of another package.
pub(crate) fn check_install_names(
    file: &crate::formats::FormatFile<'_>,
    work: &crate::engine::Work,
) -> Result<(), Reason> {
    let mut formats = crate::formats::Formats::default();
    super::yaml::read(file, work, &mut formats)?;
    let tree = formats.yaml.first().ok_or(Reason::UnknownForm)?;
    for root in documents(tree) {
        let Some(project) = root.at(&["importers", "."]) else {
            continue;
        };
        for (group, items) in project.fields() {
            if !group.ends_with("ependencies") {
                continue;
            }
            for (_, item) in items.fields() {
                let version = item
                    .text_at(&["version"])
                    .or_else(|| item.text())
                    .ok_or(Reason::UnknownForm)?;
                if without_peers(version).contains('@')
                    || item
                        .text_at(&["specifier"])
                        .is_some_and(|s| s.starts_with("npm:"))
                {
                    return Err(Reason::UnclearLink);
                }
            }
        }
    }
    Ok(())
}
