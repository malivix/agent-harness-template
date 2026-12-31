//! Exact registry versions grouped by lock file and registry name.
use super::{Answers, BaseValue, MeasureId, Readings, Reason, SideSet, View, days};
use crate::formats::{FormatKind, Formats};
use crate::measures::{dependencies::registry, registry_name};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
pub(in crate::measures) struct Packages(
    pub(in crate::measures) BTreeMap<(Arc<Path>, String), BTreeSet<String>>,
);

pub(in crate::measures) fn visit(
    formats: &Formats,
    mut take: impl FnMut(&Arc<Path>, &str, &str, &str),
) {
    for lock in &formats.locks {
        let kind = match lock.path.file_name().and_then(|s| s.to_str()) {
            Some("Cargo.lock") => "cargo",
            Some("uv.lock") => "pypi",
            Some("package-lock.json" | "pnpm-lock.yaml") => "npm",
            _ => continue,
        };
        for package in &lock.packages {
            if let Some(source) = &package.source {
                let kind = if source != "registry" && registry(kind, source) {
                    kind
                } else {
                    ""
                };
                take(&lock.path, kind, &package.name, &package.version);
            }
        }
    }
    for module in &formats.manifests {
        if module.path.ends_with("go.mod") {
            for dep in module.dependencies.iter().chain(&module.indirect) {
                take(&module.path, "golang", &dep.name, &dep.wanted);
            }
        }
    }
}

pub(in crate::measures) fn identity(
    kind: &str,
    name: &str,
    version: &str,
) -> Result<(String, String), Reason> {
    if kind.is_empty()
        || version.is_empty()
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+~".contains(&b))
    {
        return Err(Reason::UnclearLink);
    }
    let name = registry_name(kind, name)?;
    let key = format!("{name}@{version}");
    Ok((name, key))
}

/// Ask once per version even when several workspaces or merge bases share it.
pub(crate) fn release_items(head: &Formats, bases: &[Formats]) -> Vec<String> {
    let mut keys = BTreeSet::new();
    for formats in std::iter::once(head).chain(bases) {
        visit(formats, |_, kind, name, version| {
            if let Ok((_, key)) = identity(kind, name, version) {
                keys.insert(key);
            }
        });
    }
    keys.into_iter().collect()
}

pub(in crate::measures) fn relevant(path: &Path) -> bool {
    path.ends_with("go.mod")
        || (FormatKind::of(path) == Some(FormatKind::Lock) && !path.ends_with("go.sum"))
}

// The general lock readers can recover some rows from partial data. A maximum
// needs all packages. Apply the same structural checks as the inventory.
pub(in crate::measures) fn validate(
    view: &View<'_>,
    path: &Arc<Path>,
    text: &str,
) -> Result<(), Reason> {
    match path.file_name().and_then(|n| n.to_str()) {
        Some("Cargo.lock") => crate::formats::inventory_cargo(text)?,
        Some("package-lock.json") => {
            crate::formats::npm_development(text)?;
        }
        Some("pnpm-lock.yaml" | "uv.lock") => {
            let file = crate::formats::FormatFile { path, text };
            crate::formats::production_graph(&file, view.work())?;
        }
        Some("go.mod") => {
            if text.lines().any(|line| {
                matches!(
                    line.split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim_end_matches('('),
                    "replace" | "exclude"
                )
            }) {
                return Err(Reason::UnclearLink);
            }
        }
        _ => return Err(Reason::UnknownForm),
    }
    Ok(())
}

impl Packages {
    pub(super) fn read(
        view: &View<'_>,
        out: &mut Answers<'_>,
        row: MeasureId,
        side: SideSet,
        formats: &Formats,
    ) -> Result<Self, Reason> {
        if let Some(gap) = formats.gaps.iter().find(|g| relevant(&g.path)) {
            return Err(gap.reason);
        }
        let mut paths = BTreeSet::new();
        for lock in &formats.locks {
            if !lock.path.ends_with("go.sum") {
                if lock.path.ends_with("poetry.lock") || lock.path.ends_with("yarn.lock") {
                    return Err(Reason::UnknownForm);
                }
                paths.insert(&lock.path);
            }
        }
        paths.extend(
            formats
                .manifests
                .iter()
                .filter(|m| m.path.ends_with("go.mod"))
                .map(|m| &m.path),
        );
        for (id, file) in view.sources().numbered() {
            if !file.side.has(side) || !relevant(&file.path) {
                continue;
            }
            if !paths.remove(&file.path) {
                return Err(Reason::PartUnread);
            }
            validate(view, &file.path, &view.read_text(file)?)?;
            out.inspected(row, side, id);
        }
        if !paths.is_empty() {
            return Err(Reason::PartUnread);
        }
        let mut found = Self::default();
        let mut status = Ok(());
        visit(formats, |path, kind, name, version| {
            if status.is_ok() {
                status = view
                    .work()
                    .draw(1)
                    .and_then(|()| identity(kind, name, version))
                    .map(|(name, key)| {
                        found
                            .0
                            .entry((Arc::clone(path), name))
                            .or_default()
                            .insert(key);
                    });
            }
        });
        status.map(|()| found)
    }

    pub(super) fn previous(
        &self,
        package: &(Arc<Path>, String),
        key: &str,
        count: usize,
        history: &Readings<'_>,
    ) -> BaseValue {
        let Some(old) = self.0.get(package) else {
            return BaseValue::Absent;
        };
        let previous = if old.contains(key) {
            key
        } else if count == 1
            && old.len() == 1
            && let Some(single) = old.first()
        {
            single
        } else {
            return BaseValue::Unknown(Reason::UnclearLink);
        };
        match history.get(previous) {
            Ok(entry) => BaseValue::same(days(entry.value)),
            Err(reason) => BaseValue::Unknown(reason),
        }
    }

    pub(super) fn maximum(&self, history: &Readings<'_>) -> BaseValue {
        let mut max: Option<f64> = None;
        for key in self.0.values().flatten() {
            match history.get(key) {
                Ok(record) => max = Some(max.map_or(record.value, |n| n.max(record.value))),
                Err(reason) => return BaseValue::Unknown(reason),
            }
        }
        max.map_or(BaseValue::Absent, |v| BaseValue::same(days(v)))
    }
}
