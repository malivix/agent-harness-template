//! An apidiff listing names declarations but no source file. Each listing
//! belongs to the one Go package in the directory that holds it.
//! A Rust listing belongs beside its crate manifest. Match its previous line too.
use super::{Declaration, Project, Reason, SourceLanguage, View};
use std::collections::HashSet;
use std::path::Component;
use std::path::Path;

#[derive(Default)]
pub(super) struct Reports<'a> {
    rust: HashSet<(&'a Path, u32, &'a str)>,
    sites: HashSet<(&'a Path, &'a str, &'a str)>,
}

impl<'a> Reports<'a> {
    pub(super) fn read(view: &View<'a>) -> Result<Self, Reason> {
        let mut reports = Self::default();
        let facts = super::super::completed(view, "tool_reports", "type-and-lint-findings")?;
        let mut packages = HashSet::new();
        if facts
            .iter()
            .any(|f| f.name.as_deref().is_some_and(|s| s.starts_with("semver:")))
            && let [base] = view.base_formats()?
        {
            for m in &base.manifests {
                view.work().draw(1)?;
                if m.kind == crate::formats::ManifestKind::Cargo
                    && let (Some(folder), Some(name)) = (m.path.parent(), m.name.as_deref())
                {
                    packages.insert((folder, name.replace('-', "_")));
                }
            }
        }
        for fact in facts {
            if crate::measures::tool_reports::whole_number(fact.value) != Some(1) {
                continue;
            }
            let Some((tool, name)) = fact.name.as_deref().and_then(|s| s.split_once(':')) else {
                continue;
            };
            if !matches!(tool, "apidiff" | "semver") {
                continue;
            }
            let Some((what, name)) = name.split_once(':') else {
                continue;
            };
            let Some(path) = fact.item.strip_prefix("report:") else {
                continue;
            };
            let path = Path::new(path);
            if !(path.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
                s == format!("{tool}.txt") || s.ends_with(&format!(".{tool}.txt"))
            }) && path
                .components()
                .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)))
            {
                continue;
            }
            let Some(dir) = path.parent() else { continue };
            let root = dir.strip_prefix(".").unwrap_or(dir);
            if tool == "semver" {
                if let (Ok(row), Some((package, symbol))) = (what.parse(), name.split_once(':'))
                    && packages.contains(&(root, package.to_owned()))
                {
                    reports.rust.insert((root, row, symbol));
                }
            } else {
                reports.sites.insert((root, what, name));
            }
        }
        Ok(reports)
    }

    pub(super) fn at(
        &self,
        project: &Project,
        old: &Declaration<'_>,
        current: &[Declaration<'_>],
    ) -> Option<&'static str> {
        if old.record.language == SourceLanguage::Rust
            && old.item.owner.is_none()
            && old.function.is_some()
            && current.is_empty()
            && old.file.path.ends_with("src/lib.rs")
        {
            let root = old.file.path.parent()?.parent()?;
            return self
                .rust
                .contains(&(root, old.item.lines.first, project.name(old.item.name)))
                .then_some("cargo-semver-checks");
        }
        if old.record.language != SourceLanguage::Go || old.item.owner.is_some() {
            return None;
        }
        let folder = old.file.path.parent()?;
        let what = if current.is_empty() {
            "removed"
        } else {
            "changed"
        };
        self.sites
            .contains(&(folder, what, project.name(old.item.name)))
            .then_some("apidiff")
    }
}
