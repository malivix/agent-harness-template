//! A bad source in one lock is independent of evidence for other versions.
use super::{Answers, ROW, Reason, View};
use crate::engine::answer::{BaseMatch, Gap};
use crate::engine::facts::SideSet;
use crate::formats::Formats;
use crate::measures::outside_lists::packages::{Packages, identity, relevant, validate, visit};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Scope {
    pub(super) packages: Packages,
    pub(super) gaps: BTreeMap<Arc<Path>, Reason>,
    pub(super) keys: BTreeSet<String>,
}

impl Scope {
    pub(super) fn previous(&self, path: &Arc<Path>, name: &str, key: &str) -> BaseMatch {
        let versions = self.packages.0.get(&(Arc::clone(path), name.to_owned()));
        if versions.is_some_and(|set| set.contains(key)) {
            return BaseMatch::There;
        }
        if let Some(why) = self.gaps.get(path) {
            return BaseMatch::NotKnown(Gap::file(path, *why));
        }
        BaseMatch::NotThere
    }

    // Only the first merge base has Git's rename records. An apparent
    // addition can be a move of a package at another location on the others.
    pub(super) fn unpaired(&self, path: &Arc<Path>, name: &str, key: &str) -> BaseMatch {
        let state = self.previous(path, name, key);
        if state == BaseMatch::NotThere && (self.keys.contains(key) || !self.gaps.is_empty()) {
            return BaseMatch::NotKnown(Gap::file(path, Reason::UnclearLink));
        }
        state
    }

    pub(super) fn read(
        view: &View<'_>,
        out: &mut Answers<'_>,
        side: SideSet,
        formats: &Formats,
    ) -> Result<Self, Reason> {
        let mut scope = Self::default();
        for gap in formats.gaps.iter().filter(|g| relevant(&g.path)) {
            scope.gaps.insert(Arc::clone(&gap.path), gap.reason);
        }
        let mut paths: BTreeSet<_> = formats
            .locks
            .iter()
            .map(|l| &l.path)
            .filter(|p| relevant(p))
            .collect();
        paths.extend(
            formats
                .manifests
                .iter()
                .filter(|m| m.path.ends_with("go.mod"))
                .map(|m| &m.path),
        );
        let mut valid = BTreeSet::new();
        for (id, file) in view.sources().numbered() {
            if !file.side.has(side) || !relevant(&file.path) {
                continue;
            }
            if !paths.remove(&file.path) {
                scope
                    .gaps
                    .entry(Arc::clone(&file.path))
                    .or_insert(Reason::PartUnread);
                continue;
            }
            if scope.gaps.contains_key(&file.path) {
                continue;
            }
            match view
                .read_text(file)
                .and_then(|text| validate(view, &file.path, &text))
            {
                Ok(()) => {
                    out.inspected(ROW, side, id);
                    valid.insert(&file.path);
                }
                Err(why) => {
                    scope.gaps.insert(Arc::clone(&file.path), why);
                }
            }
        }
        for path in paths {
            scope.gaps.insert(Arc::clone(path), Reason::PartUnread);
        }
        for (path, reason) in &scope.gaps {
            out.unresolved_item(ROW, Gap::file(path, *reason));
        }
        let mut unresolved = 0;
        let mut work = Ok(());
        visit(formats, |path, kind, name, version| {
            if work.is_err() || !valid.contains(path) {
                return;
            }
            work = view.work().draw(1);
            match identity(kind, name, version) {
                Ok((name, key)) => {
                    scope.keys.insert(key.clone());
                    scope
                        .packages
                        .0
                        .entry((Arc::clone(path), name))
                        .or_default()
                        .insert(key);
                }
                Err(reason) => {
                    scope.gaps.insert(Arc::clone(path), reason);
                    unresolved += 1;
                    let key = safe_label(path, name, version, unresolved);
                    out.unresolved_item(ROW, super::licence_gap(path, &key, reason));
                }
            }
        });
        work?;
        Ok(scope)
    }
}

// Use only the file format to validate display names. An unknown source
// can never become evidence of a match to a public registry.
fn safe_label(path: &Path, name: &str, version: &str, index: usize) -> String {
    let format = match path.file_name().and_then(|s| s.to_str()) {
        Some("Cargo.lock") => "cargo",
        Some("uv.lock") => "pypi",
        Some("go.mod") => "golang",
        _ => "npm",
    };
    if identity(format, name, version).is_ok() {
        format!("{name}@{version}")
    } else {
        format!("unidentified package {index}")
    }
}
