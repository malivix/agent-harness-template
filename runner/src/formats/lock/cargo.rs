//! Reads `Cargo.lock`, versions 2 to 4.

use super::super::LockedPackage;
use super::super::settings::Node;
use super::keys::Keys;
use super::once;
use crate::engine::answer::Reason;

pub(super) fn read(root: &Node<'_>) -> Result<Vec<LockedPackage>, Reason> {
    // Version 1 keeps the hashes in a table of their own.
    if root.at(&["metadata"]).is_some() || root.at(&["root"]).is_some() {
        return Err(Reason::UnknownForm);
    }
    let rows = root.items_at(&["package"]);
    let of = |node: &Node<'_>, key| node.text_at(&[key]).map(str::to_owned);
    let packages = rows.iter().map(|node| {
        Ok(LockedPackage {
            name: of(node, "name").ok_or(Reason::UnknownForm)?,
            version: of(node, "version").ok_or(Reason::UnknownForm)?,
            source: of(node, "source"),
            needs: Some(Vec::new()),
            line: node.line,
        })
    });
    let mut packages: Vec<LockedPackage> = packages.collect::<Result<_, _>>()?;
    let keys = Keys::new(&packages);
    for (package, node) in packages.iter_mut().zip(rows) {
        let needs = node.items_at(&["dependencies"]).iter().map(|need| {
            // `name`, `name version` or `name version (source)`.
            let mut parts = need.text().ok_or(Reason::UnknownForm)?.splitn(3, ' ');
            let name = parts.next().unwrap_or_default();
            let version = parts.next();
            let source = parts.next().map(|text| text.trim_matches(['(', ')']));
            keys.find(name, version, source)
        });
        package.needs = Some(once(needs.collect::<Result<_, _>>()?));
    }
    Ok(packages)
}
