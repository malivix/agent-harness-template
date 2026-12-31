//! Exclude dependencies reachable only through test tools. Never drop unrelated, unlinked rows.
use super::{Reason, View};
use crate::engine::Work;
use crate::formats::{
    DependencyKind, FormatFile, LockFile, LockedPackage, Manifest, production_graph,
};
use cargo_metadata::semver::{Version, VersionReq};
use std::collections::{HashMap, HashSet};

fn reachable(packages: &[LockedPackage], work: &Work) -> Result<HashSet<usize>, Reason> {
    let mut seen = HashSet::new();
    let mut todo: Vec<_> = packages
        .iter()
        .enumerate()
        .filter(|(_, p)| p.source.is_none())
        .map(|(i, _)| i)
        .collect();
    while let Some(i) = todo.pop() {
        work.draw(1)?;
        if seen.insert(i) {
            let package = packages.get(i).ok_or(Reason::UnknownForm)?;
            let needs = package.needs.as_ref().ok_or(Reason::UnknownForm)?;
            work.draw(needs.len() as u64)?;
            todo.extend(needs.iter().map(|&id| id as usize));
        }
    }
    Ok(seen)
}

pub(super) type Members<'a> = HashMap<&'a str, Option<&'a Manifest>>;

fn development_only(
    p: &LockedPackage,
    uses: &[&crate::formats::Dependency],
) -> Result<bool, Reason> {
    if p.source.is_none() || !uses.iter().any(|d| d.kind == DependencyKind::Development) {
        return Ok(false);
    }
    let version = Version::parse(&p.version).map_err(|_parse| Reason::UnknownForm)?;
    let mut matched = false;
    for d in uses {
        let req = VersionReq::parse(&d.wanted).map_err(|_parse| Reason::UnclearLink)?;
        if req.matches(&version) {
            if d.kind != DependencyKind::Development {
                return Ok(false);
            }
            matched = true;
        }
    }
    matched.then_some(true).ok_or(Reason::UnclearLink)
}

fn cargo(
    lock: &LockFile,
    members: &Members<'_>,
    work: &Work,
) -> Result<Vec<LockedPackage>, Reason> {
    let mut filtered = lock.packages.clone();
    for root in filtered.iter_mut().filter(|p| p.source.is_none()) {
        let Some(member) = members.get(root.name.as_str()) else {
            continue;
        };
        let m = member.ok_or(Reason::UnclearLink)?;
        if m.version.as_ref().is_some_and(|v| v != &root.version) {
            return Err(Reason::UnclearLink);
        }
        let mut rules = HashMap::<&str, Vec<_>>::new();
        for dep in &m.dependencies {
            work.draw(1)?;
            rules.entry(&dep.name).or_default().push(dep);
        }
        let links = root.needs.as_mut().ok_or(Reason::UnknownForm)?;
        let mut kept = Vec::new();
        for &id in links.iter() {
            let p = lock.packages.get(id as usize).ok_or(Reason::UnknownForm)?;
            let uses = rules.get(p.name.as_str()).map_or(&[][..], Vec::as_slice);
            work.draw(1 + uses.len() as u64)?;
            if !development_only(p, uses)? {
                kept.push(id);
            }
        }
        *links = kept;
    }
    Ok(filtered)
}

pub(super) fn development(
    view: &View<'_>,
    lock: &LockFile,
    text: &str,
    members: &Members<'_>,
) -> Result<HashSet<usize>, Reason> {
    let work = view.work();
    work.draw(lock.packages.len() as u64)?;
    let file = FormatFile {
        path: &lock.path,
        text,
    };
    let filtered = match lock.path.file_name().and_then(|n| n.to_str()) {
        Some("Cargo.lock") => {
            crate::formats::inventory_cargo(text)?;
            if members.is_empty() {
                return Ok(HashSet::new());
            }
            cargo(lock, members, work)?
        }
        Some("package-lock.json") => return crate::formats::npm_development(text),
        Some("uv.lock" | "pnpm-lock.yaml") => production_graph(&file, work)?,
        _ => return Err(Reason::UnknownForm),
    };
    let after = reachable(&filtered, work)?;
    // pnpm can append local link targets that exist only in the development graph.
    let mut skip = HashSet::new();
    let before = reachable(&lock.packages, work)?;
    for (i, old) in lock.packages.iter().enumerate() {
        if !before.contains(&i) || old.source.is_none() {
            continue;
        }
        let p = filtered.get(i).ok_or(Reason::UnknownForm)?;
        if old.name != p.name || old.version != p.version || old.source != p.source {
            return Err(Reason::UnclearLink);
        }
        if !after.contains(&i) {
            skip.insert(i);
        }
    }
    Ok(skip)
}
