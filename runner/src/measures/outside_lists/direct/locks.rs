//! An exact selection requires a direct edge from this project, not just a name in a lock.
use super::{ManifestKind, Reason, Work, matches, registry};
use crate::formats::{Formats, LockFile, Manifest};
use crate::measures::dependencies;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

type Folder<'a> = (&'a Path, ManifestKind);
pub(super) struct Index<'a>(BTreeMap<Folder<'a>, Option<&'a LockFile>>);

pub(super) struct Selection<'a> {
    pub path: &'a Arc<Path>,
    versions: BTreeMap<String, BTreeSet<String>>,
}

impl<'a> Index<'a> {
    pub(super) fn new(head: &'a Formats, work: &Work) -> Result<Self, Reason> {
        let mut locks = BTreeMap::new();
        for lock in &head.locks {
            work.draw(1)?;
            let kind = match lock.path.file_name().and_then(|f| f.to_str()) {
                Some("Cargo.lock") => ManifestKind::Cargo,
                Some("uv.lock") => ManifestKind::Python,
                Some("pnpm-lock.yaml" | "package-lock.json") => ManifestKind::Npm,
                _ => continue,
            };
            let folder = lock.path.parent().ok_or(Reason::UnclearLink)?;
            locks
                .entry((folder, kind))
                .and_modify(|l| *l = None)
                .or_insert(Some(lock));
        }
        for gap in &head.gaps {
            work.draw(1)?;
            let kind = match gap.path.file_name().and_then(|f| f.to_str()) {
                Some("yarn.lock" | "pnpm-lock.yaml" | "package-lock.json") => ManifestKind::Npm,
                Some("uv.lock" | "poetry.lock") => ManifestKind::Python,
                Some("Cargo.lock") => ManifestKind::Cargo,
                _ => continue,
            };
            locks.insert((gap.path.parent().ok_or(Reason::UnclearLink)?, kind), None);
        }
        Ok(Self(locks))
    }

    pub(super) fn direct(&self, m: &'a Manifest, work: &Work) -> Result<Selection<'a>, Reason> {
        let bad = Reason::UnclearLink;
        if m.kind == ManifestKind::GoModule {
            return Ok(Selection {
                path: &m.path,
                versions: BTreeMap::new(),
            });
        }
        let lock = self
            .0
            .get(&(m.folder(), m.kind))
            .copied()
            .flatten()
            .ok_or(bad)?;
        let owner = if lock.path.ends_with("pnpm-lock.yaml") {
            "."
        } else {
            m.name.as_deref().unwrap_or_default()
        };
        work.draw(lock.packages.len() as u64)?;
        let mut roots = lock
            .packages
            .iter()
            .filter(|p| p.source.is_none() && p.name == owner);
        let root = roots.next().ok_or(bad)?;
        if roots.next().is_some()
            || (!root.version.is_empty() && m.version.as_ref().is_some_and(|v| *v != root.version))
        {
            return Err(bad);
        }
        let mut versions = BTreeMap::<String, BTreeSet<String>>::new();
        let mut names = BTreeSet::new();
        let kind = registry(m.kind);
        for &id in root.needs.as_ref().ok_or(bad)? {
            work.draw(1)?;
            let p = lock.packages.get(id as usize).ok_or(bad)?;
            if m.kind == ManifestKind::Npm
                && !names.insert(crate::measures::registry_name("npm", &p.name)?)
            {
                return Err(Reason::UnclearLink);
            }
            let Some(source) = &p.source else {
                continue;
            };
            if source == "registry" || !dependencies::registry(kind, source) {
                continue;
            }
            let (name, key) = super::super::packages::identity(kind, &p.name, &p.version)?;
            versions.entry(name).or_default().insert(key);
        }
        Ok(Selection {
            path: &lock.path,
            versions,
        })
    }
}

impl Selection<'_> {
    pub(super) fn key(
        &self,
        m: &Manifest,
        name: &str,
        dep: &crate::formats::Dependency,
    ) -> Result<String, Reason> {
        if m.kind == ManifestKind::GoModule {
            return super::super::packages::identity("golang", &dep.name, &dep.wanted).map(|p| p.1);
        }
        let bad = Reason::UnclearLink;
        let keys = self.versions.get(name).ok_or(bad)?;
        if keys.len() != 1 {
            return Err(bad);
        }
        let key = keys.first().ok_or(bad)?;
        let (_, version) = key.rsplit_once('@').ok_or(bad)?;
        if !matches(m.kind, &dep.wanted, version) {
            return Err(bad);
        }
        Ok(key.clone())
    }
}
