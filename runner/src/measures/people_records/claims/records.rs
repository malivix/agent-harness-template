//! A successful suite does not establish that it selected a particular test.
use crate::engine::answer::Reason;
use crate::ledger::Class;
use crate::measures::{PastRuns, View};
use std::collections::{HashMap, HashSet};

/// Empty test identity means the whole step. Conflicting results stay open.
#[derive(Default)]
pub(super) struct Records<'a> {
    by_id: HashMap<(&'a str, &'a str, &'a str), Option<bool>>,
}

impl<'a> Records<'a> {
    fn add(&mut self, tree: &'a str, step: &'a str, test: &'a str, passed: Option<bool>) {
        let known = self.by_id.entry((tree, step, test)).or_insert(passed);
        if *known != passed {
            *known = None;
        }
    }

    pub(super) fn read(view: &View<'_>, past: &'a PastRuns) -> Result<Self, Reason> {
        let mut records = Self::default();
        for run in &past.runs {
            let Some(tree) = run.tree.as_deref() else {
                continue;
            };
            if run.kind != "run" || run.class != Class::Run || run.wall_ms.is_none() {
                continue;
            }
            view.work()
                .draw(1 + run.steps.len() as u64 + run.completed_stops.len() as u64)?;
            let stops: HashSet<_> = run.completed_stops.iter().collect();
            let mut failed = HashSet::new();
            for (step, end) in &run.steps {
                match end.as_str() {
                    "clean" | "findings" => records.add(tree, step, "", Some(true)),
                    "fail" if stops.contains(step) => {
                        records.add(tree, step, "", Some(false));
                        failed.insert(step);
                    }
                    _ => (),
                }
            }
            let Some(ids) = &run.failures else { continue };
            view.work().draw(ids.tests.len() as u64)?;
            for (step, test) in &ids.tests {
                if failed.contains(step) && !test.is_empty() {
                    records.add(tree, step, test, Some(false));
                }
            }
        }
        if let Ok(receipts) = &past.receipts {
            for item in receipts {
                view.work().draw(1)?;
                if item.test.is_empty() {
                    continue;
                }
                let passed = match item.result.as_str() {
                    "passed" => Some(true),
                    "failed" => Some(false),
                    _ => None,
                };
                records.add(&item.tree, &item.step, &item.test, passed);
            }
        }
        Ok(records)
    }

    pub(super) fn passed(&self, tree: &str, step: &str, test: &str) -> Option<bool> {
        self.by_id.get(&(tree, step, test)).copied().flatten()
    }

    pub(super) fn fixed(
        &self,
        head: &str,
        bases: &[String],
        step: &str,
        test: &str,
    ) -> Option<bool> {
        if test.len() != 64
            || !test
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return None;
        }
        let passed = self.passed(head, step, test)?;
        if !passed {
            return Some(false);
        }
        bases
            .iter()
            .all(|base| self.passed(base, step, test) == Some(false))
            .then_some(true)
    }
}
