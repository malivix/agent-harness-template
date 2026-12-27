//! Reads `Cargo.toml` (<https://doc.rust-lang.org/cargo/reference/manifest.html>).

use std::collections::HashSet;

use super::super::settings::{Node, Value};
use super::super::{Dependency, DependencyKind, Manifest};
use super::{ManifestEntry, TargetKind, need};
use crate::counted::{self, Compared};
use crate::engine::answer::Reason;

/// Stands for a value that the member takes from its workspace, until that file is read too.
pub(in crate::formats) const FROM_WORKSPACE: &str = "workspace = true";

/// The tables of dependencies, also in their old writing.
const NEEDS: [(&str, DependencyKind); 5] = [
    ("dependencies", DependencyKind::Normal),
    ("dev-dependencies", DependencyKind::Development),
    ("dev_dependencies", DependencyKind::Development),
    ("build-dependencies", DependencyKind::Build),
    ("build_dependencies", DependencyKind::Build),
];

/// The lists of targets, each with the key that turns the search by place off.
const TARGETS: [(&str, &str, TargetKind); 4] = [
    ("bin", "autobins", TargetKind::Program),
    ("example", "autoexamples", TargetKind::Example),
    ("test", "autotests", TargetKind::Test),
    ("bench", "autobenches", TargetKind::Benchmark),
];

pub(super) fn read(root: &Node<'_>, mut into: Manifest) -> Result<Manifest, Reason> {
    let package = root.at(&["package"]).or_else(|| root.at(&["project"]));
    let workspace = root.at(&["workspace"]);
    if let Some(workspace) = workspace {
        let mut shared = Manifest::new(&into.path, into.kind);
        if let Some(values) = workspace.at(&["package"]) {
            describe(values, &mut shared)?;
        }
        let needs = workspace.at(&["dependencies"]);
        add_needs(needs, DependencyKind::Normal, &mut shared)?;
        shared.patched.extend(patched(root));
        into.shared = Some(Box::new(shared));
    }
    let Some(package) = package else {
        // A workspace alone has no code. Anything else is no manifest for Cargo.
        return workspace.map(|_| into).ok_or(Reason::UnknownForm);
    };
    if package.text_at(&["name"]).is_none() {
        return Err(Reason::UnknownForm);
    }
    describe(package, &mut into)?;
    let targets = root.fields_at(&["target"]).iter().map(|(_, table)| table);
    for table in std::iter::once(root).chain(targets) {
        for (key, kind) in NEEDS {
            add_needs(table.at(&[key]), kind, &mut into)?;
        }
    }
    let patched: Vec<String> = patched(root).collect();
    let patched: HashSet<Compared<'_>> = patched.iter().map(|name| Compared(name)).collect();
    for need in &mut into.dependencies {
        counted::add(1);
        need.is_local |= patched.contains(&Compared(&need.name));
    }
    add_targets(root, package, &mut into)?;
    let takes = |text: &Option<String>| text.as_deref() == Some(FROM_WORKSPACE);
    let mut needs = into.dependencies.iter();
    let is_member = takes(&into.version)
        || takes(&into.licence)
        || needs.any(|need| need.wanted == FROM_WORKSPACE);
    // The workspace of a member that names it need not be the next one above.
    let named = package.text_at(&["workspace"]);
    if is_member && named.is_some_and(|path| path.trim_end_matches('/') != "..") {
        return Err(Reason::UnknownForm);
    }
    Ok(into)
}

/// The packages that `[patch]` takes from a folder, for all crates of the workspace.
fn patched(root: &Node<'_>) -> impl Iterator<Item = String> {
    let patches = root.fields_at(&["patch"]).iter();
    let patches = patches.flat_map(|(_, registry)| registry.fields());
    let patches = patches.filter(|(_, own)| own.text_at(&["path"]).is_some());
    patches.map(|(name, own)| own.text_at(&["package"]).unwrap_or(name).to_owned())
}

fn describe(package: &Node<'_>, into: &mut Manifest) -> Result<(), Reason> {
    into.name = package.text_at(&["name"]).map(str::to_owned);
    into.version = text(package, "version")?;
    into.licence = text(package, "license")?;
    Ok(())
}

/// A text, or [`FROM_WORKSPACE`].
fn text(table: &Node<'_>, key: &str) -> Result<Option<String>, Reason> {
    let Some(node) = table.at(&[key]) else {
        return Ok(None);
    };
    if node.flag_at(&["workspace"]) == Some(true) {
        return Ok(Some(FROM_WORKSPACE.to_owned()));
    }
    let text = node.text().ok_or(Reason::UnknownForm)?;
    Ok(Some(text.to_owned()))
}

fn add_needs(
    table: Option<&Node<'_>>,
    kind: DependencyKind,
    into: &mut Manifest,
) -> Result<(), Reason> {
    for (name, node) in table.map_or(&[][..], Node::fields) {
        let of = |key| node.text_at(&[key]);
        let wanted = if node.flag_at(&["workspace"]) == Some(true) {
            FROM_WORKSPACE
        } else {
            let texts = [node.text(), of("version"), of("git"), of("path")];
            let wanted = texts.into_iter().flatten().next();
            // `foo = {}` and `foo = { registry = "x" }` take any version.
            let is_table = matches!(node.value, Value::Table(_));
            wanted
                .or(is_table.then_some("*"))
                .ok_or(Reason::UnknownForm)?
        };
        let is_optional =
            kind == DependencyKind::Normal && node.flag_at(&["optional"]) == Some(true);
        let kind = if is_optional {
            DependencyKind::Optional
        } else {
            kind
        };
        let package = of("package").unwrap_or(name);
        let need = Dependency {
            is_local: of("path").is_some(),
            ..need(package, wanted, kind, node.line)
        };
        into.add(name, need);
    }
    Ok(())
}

fn add_targets(root: &Node<'_>, package: &Node<'_>, into: &mut Manifest) -> Result<(), Reason> {
    let entry = |kind, node: &Node<'_>| ManifestEntry {
        kind,
        name: node.text_at(&["name"]).map(str::to_owned),
        path: node.text_at(&["path"]).map(str::to_owned),
    };
    let library = root.at(&["lib"]);
    into.entries
        .extend(library.map(|node| entry(TargetKind::Library, node)));
    if library.is_none() && package.flag_at(&["autolib"]) != Some(false) {
        into.searched.push(TargetKind::Library);
    }
    // Before 2018 a list of targets turned the search off
    // (<https://doc.rust-lang.org/cargo/reference/cargo-targets.html#target-auto-discovery>).
    let edition = text(package, "edition")?;
    let is_old = edition.is_none_or(|edition| edition == "2015");
    for (key, switch, kind) in TARGETS {
        let own = root.items_at(&[key]);
        into.entries
            .extend(own.iter().map(|node| entry(kind, node)));
        let is_on = package.flag_at(&[switch]);
        if is_on.unwrap_or(own.is_empty() || !is_old) {
            into.searched.push(kind);
        }
    }
    let script = package.at(&["build"]);
    let mut build = |path: &str| {
        into.entries.push(ManifestEntry {
            kind: TargetKind::Build,
            name: None,
            path: Some(path.to_owned()),
        });
    };
    match script.map(|node| &node.value) {
        None => into.searched.push(TargetKind::Build),
        Some(Value::Text(path)) => build(path),
        Some(Value::Plain(flag)) if flag == "false" => {}
        Some(Value::Plain(flag)) if flag == "true" => build("build.rs"),
        Some(Value::List(paths)) => paths.iter().filter_map(Node::text).for_each(build),
        Some(Value::Plain(_) | Value::Table(_)) => return Err(Reason::UnknownForm),
    }
    Ok(())
}
