//! Reads `uv.lock`, version 1.

use super::super::LockedPackage;
use super::super::settings::{Node, Value};
use super::keys::Keys;
use super::once;
use crate::engine::answer::Reason;

pub(super) fn read<const WITH_DEV: bool>(root: &Node<'_>) -> Result<Vec<LockedPackage>, Reason> {
    let form = root.at(&["version"]).map(|node| &node.value);
    if form != Some(&Value::Plain("1".into())) {
        return Err(Reason::UnknownForm);
    }
    let rows = root.items_at(&["package"]);
    let packages = rows.iter().map(|node| {
        let source = source(node)?;
        // uv leaves the version out when a program of the project makes it.
        let version = node.text_at(&["version"]);
        if version.is_none() && source.is_some() {
            return Err(Reason::UnknownForm);
        }
        let name = node.text_at(&["name"]).ok_or(Reason::UnknownForm)?;
        Ok(LockedPackage {
            name: name.to_owned(),
            version: version.unwrap_or_default().to_owned(),
            source: source.map(str::to_owned),
            needs: Some(Vec::new()),
            line: node.line,
        })
    });
    let mut packages: Vec<LockedPackage> = packages.collect::<Result<_, _>>()?;
    let keys = Keys::new(&packages);
    for (package, node) in packages.iter_mut().zip(rows) {
        let groups = [&["optional-dependencies"], &["dev-dependencies"]];
        let groups = groups
            .into_iter()
            .take(1 + usize::from(WITH_DEV))
            .flat_map(|group| node.fields_at(group));
        let groups = groups.flat_map(|(_, list)| list.items_at(&[]));
        let needs = node.items_at(&["dependencies"]).iter().chain(groups);
        let needs = needs.map(|need| {
            let name = need.text_at(&["name"]).ok_or(Reason::UnknownForm)?;
            let version = need.text_at(&["version"]);
            // The source is clear only together with a version: `Keys` has no other pair.
            let source = version.and(need.at(&["source"])).map(|_| source(need));
            let source = source.transpose()?.map(Option::unwrap_or_default);
            keys.find(name, version, source)
        });
        package.needs = Some(once(needs.collect::<Result<_, _>>()?));
    }
    Ok(packages)
}

/// Where a package comes from. `None` for one of the project.
fn source<'n>(node: &'n Node<'_>) -> Result<Option<&'n str>, Reason> {
    let of = |key| node.text_at(&["source", key]);
    let outside = [of("registry"), of("git"), of("url"), of("path")];
    let outside = outside.into_iter().flatten().next();
    let own = [of("editable"), of("virtual"), of("directory")];
    if outside.is_none() && own.into_iter().flatten().next().is_none() {
        return Err(Reason::UnknownForm);
    }
    Ok(outside)
}
