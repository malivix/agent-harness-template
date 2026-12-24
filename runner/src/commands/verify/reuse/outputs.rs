//! Which step wrote which ignored file.
//!
//! Many steps write a file that Git ignores: a lint cache, a coverage report, a build. By its
//! time alone, each such write would end the passes of the other steps, and two steps would do so
//! for ever. So a file that is as a step left it counts by the inputs of that step, and only for
//! the steps that run after it: a fresh checkout has no such file when the earlier steps run.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::ignored::{Files, hash_of};

/// The record of this checkout.
pub(super) const FILE: &str = ".harness/state/outputs.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Outputs {
    /// What each step last read: the key of its pass, or a text that never comes again.
    steps: BTreeMap<String, String>,
    files: BTreeMap<PathBuf, Output>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Output {
    stamp: u64,
    by: BTreeSet<String>,
}

impl Outputs {
    pub(super) fn load(root: &Path) -> Self {
        std::fs::read(root.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Records what `step` did between `before` and `now`. False when it changed or deleted a file
    /// that it never wrote until now: perhaps somebody else did so while it ran.
    pub(super) fn record(&mut self, step: &str, key: String, before: &Files, now: &Files) -> bool {
        self.steps.insert(step.to_owned(), key);
        let mut before: HashMap<&Path, u64> = before
            .iter()
            .map(|(path, stamp)| (path.as_path(), *stamp))
            .collect();
        let mut only_own = true;
        for (path, stamp) in now {
            let old = before.remove(path.as_path());
            if old == Some(*stamp) || path.to_str().is_none() {
                continue;
            }
            only_own &= old.is_none() || self.wrote(step, path);
            let output = self.files.entry(path.clone()).or_insert_with(|| Output {
                stamp: *stamp,
                by: BTreeSet::new(),
            });
            output.stamp = *stamp;
            output.by.insert(step.to_owned());
        }
        only_own && before.keys().all(|gone| self.wrote(step, gone))
    }

    fn wrote(&self, step: &str, path: &Path) -> bool {
        let output = self.files.get(path);
        output.is_some_and(|output| output.by.contains(step))
    }

    /// The stamp of `files` for `step`, where `order` has the place of each step.
    pub(super) fn stamp(
        &self,
        step: &str,
        order: &BTreeMap<String, usize>,
        files: &Files,
    ) -> String {
        let place = order.get(step);
        let parts: Vec<(&Path, u64)> = files
            .iter()
            .filter_map(|(path, stamp)| {
                let known = self.files.get(path).filter(|output| {
                    output.stamp == *stamp && output.by.iter().all(|by| order.contains_key(by))
                });
                let Some(output) = known else {
                    return Some((path.as_path(), *stamp));
                };
                if output.by.contains(step) {
                    return Some((path.as_path(), 0));
                }
                let earlier = output.by.iter().filter(|by| order.get(*by) < place);
                let read: Vec<_> = earlier.map(|by| (by, self.steps.get(by))).collect();
                (!read.is_empty()).then(|| (path.as_path(), hash_of(&read)))
            })
            .collect();
        format!("{:016x}", hash_of(&parts))
    }

    /// Leaves out the files that are gone. Without a file there is nothing to record.
    pub(super) fn keep_only(&mut self, files: &Files) {
        let present: BTreeSet<&Path> = files.iter().map(|(path, _)| path.as_path()).collect();
        self.files
            .retain(|path, _| present.contains(path.as_path()));
        if self.files.is_empty() {
            self.steps.clear();
        }
    }
}
