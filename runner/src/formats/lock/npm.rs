//! Reads `package-lock.json`, versions 2 and 3
//! (<https://docs.npmjs.com/cli/configuring-npm/package-lock-json>).

use std::collections::HashMap;

use super::super::LockedPackage;
use super::super::settings::Node;
use super::{REGISTRY, next, once};
use crate::engine::Work;
use crate::engine::answer::Reason;

const FOLDER: &str = "node_modules/";

/// The lists of needs, and whether each of them must be there.
const NEEDS: [(&str, bool); 4] = [
    ("dependencies", true),
    ("devDependencies", true),
    ("optionalDependencies", false),
    ("peerDependencies", false),
];

pub(super) fn read(root: &Node<'_>, work: &Work) -> Result<Vec<LockedPackage>, Reason> {
    // Version 1 has only `dependencies`.
    let rows = root.at(&["packages"]).ok_or(Reason::UnknownForm)?.fields();
    let mut packages = Vec::new();
    let mut places: HashMap<&str, u32> = HashMap::new();
    let is_link = |node: &Node<'_>| node.flag_at(&["link"]) == Some(true);
    for (path, node) in rows.iter().filter(|(_, node)| !is_link(node)) {
        places.insert(path.as_ref(), next(&packages)?);
        packages.push(package(path, node)?);
    }
    // A link stands for a package of the project, which has a row of its own.
    for (path, node) in rows.iter().filter(|(_, node)| is_link(node)) {
        let target = node.text_at(&["resolved"]).ok_or(Reason::UnknownForm)?;
        let at = *places.get(target).ok_or(Reason::UnknownForm)?;
        places.insert(path.as_ref(), at);
    }
    let own = rows.iter().filter(|(_, node)| !is_link(node));
    for (package, (path, node)) in packages.iter_mut().zip(own) {
        package.needs = Some(once(needs(path, node, &places, work)?));
    }
    Ok(packages)
}

fn package(path: &str, node: &Node<'_>) -> Result<LockedPackage, Reason> {
    let of = |key| node.text_at(&[key]).map(str::to_owned);
    // What does not stand in `node_modules` belongs to the project.
    let outside = path.rsplit_once(FOLDER).map(|(_, name)| name.to_owned());
    let is_outside = outside.is_some();
    let version = of("version");
    if is_outside && version.is_none() {
        return Err(Reason::UnknownForm);
    }
    Ok(LockedPackage {
        name: of("name").or(outside).unwrap_or_else(|| path.to_owned()),
        version: version.unwrap_or_default(),
        source: is_outside.then(|| of("resolved").unwrap_or_else(|| REGISTRY.to_owned())),
        needs: Some(Vec::new()),
        line: node.line,
    })
}

fn needs(
    path: &str,
    node: &Node<'_>,
    places: &HashMap<&str, u32>,
    work: &Work,
) -> Result<Vec<u32>, Reason> {
    let mut found = Vec::new();
    for (key, is_needed) in NEEDS {
        for (name, _) in node.fields_at(&[key]) {
            let place = place(path, name, places, work)?;
            // npm leaves an optional one out where it does not fit.
            if place.is_none() && is_needed {
                return Err(Reason::UnknownForm);
            }
            found.extend(place);
        }
    }
    Ok(found)
}

/// Looks into `node_modules` of each folder upwards, as Node does.
fn place(
    path: &str,
    name: &str,
    places: &HashMap<&str, u32>,
    work: &Work,
) -> Result<Option<u32>, Reason> {
    let mut above = Some(path);
    while let Some(at) = above {
        work.draw(1 + at.len() as u64 / 8)?;
        let slash = if at.is_empty() { "" } else { "/" };
        if let Some(&place) = places.get(format!("{at}{slash}{FOLDER}{name}").as_str()) {
            return Ok(Some(place));
        }
        let next = at.rsplit_once('/').map_or("", |(folder, _)| folder);
        above = (!at.is_empty()).then_some(next);
    }
    Ok(None)
}
