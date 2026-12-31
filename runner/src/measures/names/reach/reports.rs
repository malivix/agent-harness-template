//! Match a tool's current unused-name diagnosis to the declaration the
//! comparison found. Only a completed report can corroborate an absence.
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::engine::answer::Reason;
use crate::measures::View;

const LINT: &str = "type-and-lint-findings";

#[derive(Default)]
pub(super) struct Reports<'a> {
    sites: HashMap<(&'a Path, u32, Option<&'a str>), &'static str>,
    multiple: HashSet<(&'a Path, u32)>,
}

impl<'a> Reports<'a> {
    pub(super) fn read(view: &View<'a>) -> Result<Self, Reason> {
        let mut result = Self::default();
        let Some(evidence) = view.optional_evidence("tool_reports")? else {
            return Ok(result);
        };
        let Some(done) = evidence.done.get(LINT) else {
            return Ok(result);
        };
        let work = view.work();
        work.draw((done.len() + evidence.facts.len()) as u64)?;
        let done: HashSet<_> = done.iter().collect();
        let mut unnamed = false;
        for fact in evidence.facts_of(LINT) {
            if !done.contains(&fact.item)
                || crate::measures::tool_reports::whole_number(fact.value) != Some(1)
            {
                continue;
            }
            let (Some(path), Some(line), Some(rule)) =
                (fact.path.as_deref(), fact.line, fact.name.as_deref())
            else {
                continue;
            };
            let (rule, name) = rule
                .split_once(':')
                .map_or((rule, None), |(rule, name)| (rule, Some(name)));
            let label = match rule {
                "vulture" => "vulture",
                "TS6133" | "6133" => "TS6133",
                "deadcode" => "deadcode",
                "dead_code" => "dead_code",
                "U1000" => "U1000",
                _ => continue,
            };
            unnamed |= name.is_none();
            result.sites.insert((Path::new(path), line, name), label);
        }
        if unnamed {
            result.mark_shared_lines(view)?;
        }
        Ok(result)
    }

    fn mark_shared_lines(&mut self, view: &View<'a>) -> Result<(), Reason> {
        let work = view.work();
        let mut seen = HashSet::new();
        for record in view.head().records() {
            work.draw(1 + record.items.len() as u64)?;
            let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
            for item in &record.items {
                let site = (&*file.path, item.lines.first);
                if !seen.insert(site) {
                    self.multiple.insert(site);
                }
            }
        }
        Ok(())
    }

    pub(super) fn at(&self, path: &Path, line: u32, name: &str) -> Option<&'static str> {
        if let Some(rule) = self.sites.get(&(path, line, Some(name))) {
            return Some(rule);
        }
        if self.multiple.contains(&(path, line)) {
            return None;
        }
        self.sites.get(&(path, line, None)).copied()
    }
}
