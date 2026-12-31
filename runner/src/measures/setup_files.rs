//! Project and change checks for workflow and build files.
mod ci;
mod contrast;
mod pins;
#[cfg(test)]
mod tests;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};
use crate::formats::{Formats, YamlTree};
use std::collections::HashMap;
use std::path::Path;

pub(super) const UNIT: SetupFiles = SetupFiles;

#[derive(Debug)]
pub(super) struct SetupFiles;

impl Unit for SetupFiles {
    fn name(&self) -> UnitName {
        UnitName("setup_files")
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == contrast::ROW || row == ci::ROW || row == pins::ROW
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[ci::ROW], |rows| ci::answer(view, rows));
        out.answer_due(&[pins::ROW], |rows| pins::answer(view, rows));
        out.answer_due(&[contrast::ROW], |rows| contrast::answer(view, rows));
        Ok(())
    }
}

fn workflow(path: &Path) -> bool {
    path.parent() == Some(Path::new(".github/workflows"))
        && matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("yml" | "yaml")
        )
}

struct Files<'a> {
    yaml: HashMap<&'a Path, &'a YamlTree>,
    gaps: HashMap<&'a Path, &'a Gap>,
}

impl<'a> Files<'a> {
    fn new(formats: &'a Formats) -> Self {
        Self {
            yaml: formats.yaml.iter().map(|t| (t.path.as_ref(), t)).collect(),
            gaps: formats
                .gaps
                .iter()
                .map(|gap| (gap.path.as_ref(), gap))
                .collect(),
        }
    }

    fn tree(&self, path: &std::sync::Arc<Path>) -> Result<Tree<'a>, Gap> {
        if let Some(gap) = self.gaps.get(path.as_ref()) {
            return Err((*gap).clone());
        }
        let yaml = self
            .yaml
            .get(path.as_ref())
            .ok_or_else(|| Gap::file(path, Reason::PartUnread))?;
        let mut children = vec![vec![]; yaml.nodes.len()];
        for (i, node) in yaml.nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                children[parent as usize].push(i);
            }
        }
        Ok(Tree { yaml, children })
    }
}

/// Index direct children once so a step input cannot be mistaken for a job key.
struct Tree<'a> {
    yaml: &'a YamlTree,
    children: Vec<Vec<usize>>,
}

impl Tree<'_> {
    fn key(&self, i: usize) -> Option<&str> {
        self.yaml.nodes[i].key.as_deref()
    }
    fn child(&self, parent: usize, key: &str) -> Option<usize> {
        self.children[parent]
            .iter()
            .copied()
            .find(|&i| self.key(i) == Some(key))
    }
    fn text(&self, i: usize) -> Option<&str> {
        self.yaml.nodes[i]
            .value
            .as_ref()
            .map(crate::formats::SettingText::reveal)
    }
    fn field(&self, parent: usize, key: &str) -> Option<&str> {
        self.child(parent, key).and_then(|i| self.text(i))
    }
    fn roots(&self, key: &str) -> impl Iterator<Item = usize> {
        self.yaml
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.parent.is_none())
            .filter_map(move |(i, _)| self.child(i, key))
    }
}

#[cfg(test)]
mod contrast_tests;
