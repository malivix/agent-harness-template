//! Reads `package.json` (<https://docs.npmjs.com/cli/configuring-npm/package-json>,
//! <https://nodejs.org/api/packages.html>).

use super::super::settings::{Node, Value};
use super::super::{Dependency, DependencyKind, Manifest};
use super::{ManifestEntry, PathName, TargetKind, need};
use crate::engine::answer::Reason;

const NEEDS: [(&str, DependencyKind); 4] = [
    ("dependencies", DependencyKind::Normal),
    ("peerDependencies", DependencyKind::Normal),
    ("optionalDependencies", DependencyKind::Optional),
    ("devDependencies", DependencyKind::Development),
];

/// Starts of a version that is a folder.
const LINKS: [&str; 7] = ["workspace:", "file:", "link:", "portal:", "./", "../", "/"];

/// Where a package starts, when `exports` does not say it.
const STARTS: [&str; 6] = ["source", "types", "typings", "module", "browser", "main"];

pub(super) fn read(root: &Node<'_>, mut into: Manifest) -> Result<Manifest, Reason> {
    let Value::Table(_) = root.value else {
        return Err(Reason::UnknownForm);
    };
    let of = |path: &[&str]| root.text_at(path).map(str::to_owned);
    into.name = of(&["name"]);
    into.version = of(&["version"]);
    into.licence = of(&["license"]).or_else(|| of(&["license", "type"]));
    for (key, kind) in NEEDS {
        for (name, node) in root.fields_at(&[key]) {
            let wanted = node.text().ok_or(Reason::UnknownForm)?;
            let package = other_name(wanted).unwrap_or(name);
            let need = Dependency {
                is_local: LINKS.iter().any(|link| wanted.starts_with(link)),
                ..need(package, wanted, kind, node.line)
            };
            into.add(name, need);
        }
    }
    let mut starts = Vec::new();
    match root.at(&["exports"]) {
        Some(exports) if is_by_path(exports) => {
            for (name, node) in exports.fields() {
                let mut targets = Vec::new();
                leaves(node, &mut targets);
                if name == "." {
                    starts = targets;
                } else {
                    into.path_names.push(path_name(name, targets));
                }
            }
        }
        Some(exports) => leaves(exports, &mut starts),
        None => {}
    }
    starts.extend(STARTS.iter().filter_map(|key| of(&[key])));
    let start = |kind, path| ManifestEntry {
        kind,
        name: None,
        path: Some(path),
    };
    let starts = starts.into_iter();
    into.entries = starts
        .map(|path| start(TargetKind::Library, path))
        .collect();
    let programs = root.fields_at(&["bin"]).iter().map(|(_, node)| node);
    let programs = programs.chain(root.at(&["bin"])).filter_map(Node::text);
    into.entries
        .extend(programs.map(|path| start(TargetKind::Program, path.to_owned())));
    for (name, node) in root.fields_at(&["imports"]) {
        let mut targets = Vec::new();
        leaves(node, &mut targets);
        into.path_names.push(path_name(name, targets));
    }
    Ok(into)
}

/// The package behind another name: `bar` for `npm:bar`, `npm:bar@^1` and `workspace:bar@*`.
fn other_name(wanted: &str) -> Option<&str> {
    let ours = wanted.strip_prefix("workspace:");
    let rest = ours.or_else(|| wanted.strip_prefix("npm:"))?;
    let mut ends = rest.char_indices().skip(1);
    let name = match ends.find(|(_, sign)| *sign == '@') {
        Some((end, _)) => &rest[..end],
        // `workspace:^` is only a version.
        None if ours.is_some() => return None,
        None => rest,
    };
    // `npm:^1` is a version of the package itself.
    let is_name = name.starts_with(|sign: char| sign.is_alphabetic() || sign == '@');
    is_name.then_some(name)
}

/// True for `{ ".": ..., "./client": ... }`, and false for a path or for conditions alone.
fn is_by_path(exports: &Node<'_>) -> bool {
    let mut fields = exports.fields().iter();
    fields.next().is_some_and(|(name, _)| name.starts_with('.'))
}

fn path_name(name: &str, targets: Vec<String>) -> PathName {
    PathName {
        name: name.to_owned(),
        targets,
    }
}

/// All paths below a value of `exports`, whatever their condition: which one holds depends on who
/// runs the code. The reader of JSON limits how deep this goes.
fn leaves(node: &Node<'_>, into: &mut Vec<String>) {
    match &node.value {
        Value::Text(path) => into.push(path.clone().into_owned()),
        // `null` takes a path away.
        Value::Plain(_) => {}
        Value::List(items) => items.iter().for_each(|item| leaves(item, into)),
        Value::Table(fields) => fields.iter().for_each(|(_, own)| leaves(own, into)),
    }
}
