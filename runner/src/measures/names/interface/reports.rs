//! An apidiff listing names declarations but no source file. Each listing
//! belongs to the one Go package in the directory that holds it.
use super::{Declaration, Project, Reason, SourceLanguage, View};
use std::collections::HashSet;
use std::path::Component;
use std::path::Path;

#[derive(Default)]
pub(super) struct Reports<'a> {
    sites: HashSet<(&'a Path, &'a str, &'a str)>,
}

impl<'a> Reports<'a> {
    pub(super) fn read(view: &View<'a>) -> Result<Self, Reason> {
        let mut reports = Self::default();
        let Some(evidence) = view.optional_evidence("tool_reports")? else {
            return Ok(reports);
        };
        let row = "type-and-lint-findings";
        let Some(done) = evidence.done.get(row) else {
            return Ok(reports);
        };
        view.work()
            .draw((done.len() + evidence.facts.len()) as u64)?;
        let done: HashSet<_> = done.iter().collect();
        for fact in evidence.facts_of(row) {
            if !done.contains(&fact.item)
                || crate::measures::tool_reports::whole_number(fact.value) != Some(1)
            {
                continue;
            }
            let Some(name) = fact
                .name
                .as_deref()
                .and_then(|v| v.strip_prefix("apidiff:"))
            else {
                continue;
            };
            let Some((what, name)) = name.split_once(':') else {
                continue;
            };
            let Some(path) = fact.item.strip_prefix("report:") else {
                continue;
            };
            let path = Path::new(path);
            if !(path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s == "apidiff.txt" || s.ends_with(".apidiff.txt"))
                && path
                    .components()
                    .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)))
            {
                continue;
            }
            if let Some(dir) = path.parent() {
                reports
                    .sites
                    .insert((dir.strip_prefix(".").unwrap_or(dir), what, name));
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
